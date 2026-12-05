//! Smooth (`docs/research/smooth-motion.md`): RIFE v4.6 through `rife-ncnn-vulkan.exe` makes
//! 4 frames for each output frame, then `tmix` with 4 equal weights blends them back to one.
//!
//! For each chunk of up to [`CHUNK_FRAMES`] output frames of one span, the frames go to a
//! temporary folder as 24-bit BMP files, with the frame before the chunk in front (at the
//! start of a span: the first frame twice). RIFE runs once on the folder with 4 output frames
//! for each input frame, so output `i` is at input time `i / 4`. Output frame `j` of the chunk
//! is the mean of the RIFE frames at `j - 0.75`, `j - 0.5`, `j - 0.25` and `j` (the `tmix`
//! of 4 frames, then 1 of each 4), so the blur trails the motion as with
//! `tmix=frames=4,fps=60`. The temporary folder is deleted at the end, on an error and on
//! cancel. RIFE runs hidden (no console window) at below normal priority.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rsmpeg::ffi;

use crate::ExportError;
use crate::av::{AvPacket, CodecContext, Frame, check, download, ffmpeg_error, open_codec};
use crate::graph::Graph;
use crate::reencode::Output;

/// The most output frames in one RIFE run: 2 s at 60 fps. About 0.5 GB of BMP input and
/// 1 GB of PNG output at 1600 x 900.
pub(crate) const CHUNK_FRAMES: usize = 120;
/// RIFE frames for each output frame.
const SUBFRAMES: usize = 4;
/// RIFE threads for loading, interpolation and saving (`-j`). Saving the PNG files limits the
/// speed: 2:2:4 took 8.0 s and 4:4:12 took 4.9 s for 121 frames at 1280 x 720 (RTX 4070).
const RIFE_THREADS: &str = "4:4:12";
/// Threads of the PNG decoder that reads the RIFE frames.
const PNG_THREADS: i32 = 6;
/// The files of the helper, next to `fn8-ui.exe` or in `.dev\rife-ncnn-vulkan-20221029`.
const RIFE_EXE: &str = "rife-ncnn-vulkan.exe";
const RIFE_DLL: &str = "vcomp140.dll";
const RIFE_MODEL: &str = "rife-v4.6";
const RIFE_DEV_DIR: &str = "rife-ncnn-vulkan-20221029";
/// `CreateProcess` flags: no console window, below normal priority.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
/// How often the wait for RIFE checks the cancel flag.
const POLL: Duration = Duration::from_millis(20);
/// How often the wait for RIFE counts its output for the progress.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// The start of the name of each temporary folder in `%TEMP%`.
pub(crate) const TEMP_PREFIX: &str = "fn8-smooth-";

fn complete(dir: &Path) -> bool {
    dir.join(RIFE_EXE).is_file()
        && dir.join(RIFE_DLL).is_file()
        && dir.join(RIFE_MODEL).join("flownet.bin").is_file()
        && dir.join(RIFE_MODEL).join("flownet.param").is_file()
}

/// The folder of the RIFE helper: next to the program (the installed app), or the `.dev`
/// folder of a checkout above the program (tests and `cargo run`).
pub(crate) fn rife_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let next_to = exe.parent()?;
    if complete(next_to) {
        return Some(next_to.to_path_buf());
    }
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join(".dev").join(RIFE_DEV_DIR))
        .find(|dir| complete(dir))
}

/// True when the Smooth helper (`rife-ncnn-vulkan.exe`, `vcomp140.dll` and the `rife-v4.6`
/// model) is next to the program or in the `.dev` folder of the checkout.
pub fn smooth_available() -> bool {
    rife_dir().is_some()
}

fn io_error(path: &Path, source: std::io::Error) -> ExportError {
    ExportError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// A folder in `%TEMP%` that is deleted with all its files on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<TempDir, ExportError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "{TEMP_PREFIX}{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).map_err(|e| io_error(&path, e))?;
        Ok(TempDir(path))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if let Err(err) = std::fs::remove_dir_all(&self.0)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("cannot delete {}: {err}", self.0.display());
        }
    }
}

/// The RIFE process. Killed on drop if it still runs.
struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// Writes the 24-bit BGR frame `frame` as an uncompressed BMP file.
fn write_bmp(path: &Path, frame: &Frame) -> Result<(), ExportError> {
    // SAFETY: plain field reads of a valid BGR24 frame in memory.
    let (width, height, data, stride) = unsafe {
        let f = frame.0;
        (
            (*f).width as usize,
            (*f).height as usize,
            (*f).data[0],
            (*f).linesize[0] as isize,
        )
    };
    let row = width * 3;
    let pad = (4 - row % 4) % 4;
    let image = ((row + pad) * height) as u32;
    let mut header = Vec::with_capacity(54);
    header.extend_from_slice(b"BM");
    header.extend_from_slice(&(54 + image).to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    header.extend_from_slice(&54u32.to_le_bytes());
    header.extend_from_slice(&40u32.to_le_bytes());
    header.extend_from_slice(&(width as i32).to_le_bytes());
    header.extend_from_slice(&(height as i32).to_le_bytes());
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&24u16.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    header.extend_from_slice(&image.to_le_bytes());
    header.extend_from_slice(&2835i32.to_le_bytes());
    header.extend_from_slice(&2835i32.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    let file = File::create(path).map_err(|e| io_error(path, e))?;
    let mut out = BufWriter::with_capacity(1 << 20, file);
    let write = |out: &mut BufWriter<File>| -> std::io::Result<()> {
        out.write_all(&header)?;
        for y in (0..height).rev() {
            // SAFETY: row `y` of the frame holds at least `width * 3` bytes.
            let line = unsafe { std::slice::from_raw_parts(data.offset(y as isize * stride), row) };
            out.write_all(line)?;
            out.write_all(&[0u8; 3][..pad])?;
        }
        out.flush()
    };
    write(&mut out).map_err(|e| io_error(path, e))
}

/// The Smooth stage of one export: takes output frames in order, gives blended frames to the
/// [`Output`].
pub(crate) struct Smoother {
    rife: PathBuf,
    temp: TempDir,
    input: PathBuf,
    output: PathBuf,
    width: u32,
    height: u32,
    to_bgr: Option<Graph>,
    blend: Graph,
    png: CodecContext,
    packet: AvPacket,
    /// BMP files in the input folder.
    inputs: usize,
    /// Source times in ms of the output frames of the chunk.
    times: Vec<f64>,
    /// Source times of output frames that wait for the blend.
    pending: VecDeque<f64>,
    /// Frames into the blend.
    fed: i64,
    /// Frames out of the blend.
    blended: u64,
}

impl Smoother {
    /// The Smooth stage for `width` x `height` output frames, with the helper in `rife`.
    pub(crate) fn new(rife: &Path, width: u32, height: u32) -> Result<Smoother, ExportError> {
        let temp = TempDir::new()?;
        let input = temp.0.join("in");
        let output = temp.0.join("out");
        for dir in [&input, &output] {
            std::fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
        }
        let blend = Graph::new(
            false,
            &format!(
                "video_size={width}x{height}:pix_fmt=rgb24:time_base=1/240:pixel_aspect=1/1:colorspace=gbr:range=pc"
            ),
            ptr::null_mut(),
            "tmix=frames=4:weights='1 1 1 1',\
             scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd,format=nv12",
        )?;
        // SAFETY: the lookup reads static codec tables.
        let decoder = unsafe { ffi::avcodec_find_decoder(ffi::AV_CODEC_ID_PNG) };
        if decoder.is_null() {
            return Err(ExportError::ComponentNotFound("decoder 'png'"));
        }
        let png = CodecContext::new(decoder)?;
        // SAFETY: `png.0` is a new context for `decoder`. Frame threads decode several files
        // at once; the frames come out in order.
        unsafe {
            (*png.0).thread_count = PNG_THREADS;
            (*png.0).thread_type = ffi::FF_THREAD_FRAME as i32;
            open_codec(png.0, decoder, &[])?;
        }
        Ok(Smoother {
            rife: rife.to_path_buf(),
            temp,
            input,
            output,
            width,
            height,
            to_bgr: None,
            blend,
            png,
            packet: AvPacket::new()?,
            inputs: 0,
            times: Vec::new(),
            pending: VecDeque::new(),
            fed: 0,
            blended: 0,
        })
    }

    fn input_file(&self, index: usize) -> PathBuf {
        self.input.join(format!("{index:08}.bmp"))
    }

    /// The CUDA frame `frame` as a BGR24 frame in memory.
    fn bgr(&mut self, frame: &Frame) -> Result<Frame, ExportError> {
        let sw = download(frame)?;
        // SAFETY: plain field writes of a frame owned here: its colors are BT.709 limited
        // range (the encoder settings of fn8), as the graph expects.
        unsafe {
            (*sw.0).colorspace = ffi::AVCOL_SPC_BT709;
            (*sw.0).color_range = ffi::AVCOL_RANGE_MPEG;
            (*sw.0).pts = self.fed;
        }
        if self.to_bgr.is_none() {
            self.to_bgr = Some(Graph::new(
                false,
                &format!(
                    "video_size={}x{}:pix_fmt=nv12:time_base=1/240:pixel_aspect=1/1:colorspace=bt709:range=tv",
                    self.width, self.height
                ),
                ptr::null_mut(),
                "scale=in_color_matrix=bt709:in_range=tv:flags=accurate_rnd+full_chroma_int,format=bgr24",
            )?);
        }
        let graph = self.to_bgr.as_mut().expect("made above");
        graph.push(Some(sw))?;
        graph
            .pull()?
            .ok_or_else(|| ExportError::Smooth("the color conversion gave no frame".into()))
    }

    /// Adds the output frame `frame` (CUDA) at the source time `source_ms`. Runs RIFE when
    /// the chunk is full.
    pub(crate) fn push(
        &mut self,
        frame: &Frame,
        source_ms: f64,
        output: &mut Output<'_>,
        cancel: &AtomicBool,
    ) -> Result<(), ExportError> {
        let bgr = self.bgr(frame)?;
        if self.inputs == 0 {
            // The first frame of a span: the frame before it is itself.
            write_bmp(&self.input_file(0), &bgr)?;
            self.inputs = 1;
        }
        write_bmp(&self.input_file(self.inputs), &bgr)?;
        self.inputs += 1;
        self.times.push(source_ms);
        if self.times.len() == CHUNK_FRAMES {
            self.run_chunk(output, cancel, true)?;
        }
        Ok(())
    }

    /// Runs RIFE on the frames of the span so far. The next frame starts a new span.
    pub(crate) fn flush(
        &mut self,
        output: &mut Output<'_>,
        cancel: &AtomicBool,
    ) -> Result<(), ExportError> {
        self.run_chunk(output, cancel, false)
    }

    /// Ends the blend and sends the frames that are still in it.
    pub(crate) fn finish(&mut self, output: &mut Output<'_>) -> Result<(), ExportError> {
        self.blend.push(None)?;
        self.drain(output)?;
        if !self.pending.is_empty() {
            return Err(ExportError::Smooth(format!(
                "the blend gave {} frames too few",
                self.pending.len()
            )));
        }
        Ok(())
    }

    /// Sends each 4th frame that the blend has ready: the mean of 4 RIFE frames.
    fn drain(&mut self, output: &mut Output<'_>) -> Result<(), ExportError> {
        while let Some(frame) = self.blend.pull()? {
            self.blended += 1;
            if self.blended.is_multiple_of(SUBFRAMES as u64) {
                let source_ms = self.pending.pop_front().ok_or_else(|| {
                    ExportError::Smooth("the blend gave more frames than it got".into())
                })?;
                output.send_memory(frame, source_ms)?;
            }
        }
        Ok(())
    }

    /// Sends the PNG file `path` to the decoder (`None`: the end of the chunk).
    fn send_png(
        &mut self,
        path: Option<&Path>,
        output: &mut Output<'_>,
    ) -> Result<(), ExportError> {
        let data = match path {
            Some(path) => Some(std::fs::read(path).map_err(|e| io_error(path, e))?),
            None => None,
        };
        loop {
            // SAFETY: `av_new_packet` gives the packet `len` bytes with padding, which the
            // copy fills. The decoder takes its own reference to the packet, which is then
            // unreferenced. A null packet starts the drain.
            let ret = unsafe {
                match &data {
                    Some(data) => {
                        check(
                            "av_new_packet",
                            ffi::av_new_packet(self.packet.0, data.len() as i32),
                        )?;
                        ptr::copy_nonoverlapping(data.as_ptr(), (*self.packet.0).data, data.len());
                        // Each file is a whole picture. Without the key flag, the PNG decoder
                        // takes a packet as a difference to the picture before it (MNG).
                        (*self.packet.0).flags |= ffi::AV_PKT_FLAG_KEY as i32;
                        let ret = ffi::avcodec_send_packet(self.png.0, self.packet.0);
                        ffi::av_packet_unref(self.packet.0);
                        ret
                    }
                    None => ffi::avcodec_send_packet(self.png.0, ptr::null()),
                }
            };
            if ret == ffi::AVERROR(ffi::EAGAIN) {
                // The decoder holds frames: blend them, then send again.
                self.receive_png(output)?;
                continue;
            }
            if ret < 0 {
                return Err(ffmpeg_error("avcodec_send_packet(png)", ret));
            }
            return self.receive_png(output);
        }
    }

    /// Blends the frames that the PNG decoder has ready.
    fn receive_png(&mut self, output: &mut Output<'_>) -> Result<(), ExportError> {
        loop {
            let frame = Frame::new()?;
            // SAFETY: open decoder and valid, empty frame.
            let ret = unsafe { ffi::avcodec_receive_frame(self.png.0, frame.0) };
            if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            check("avcodec_receive_frame(png)", ret)?;
            // SAFETY: plain field reads and writes of the decoded frame owned here.
            unsafe {
                let f = frame.0;
                if (*f).format != ffi::AV_PIX_FMT_RGB24
                    || (*f).width != self.width as i32
                    || (*f).height != self.height as i32
                {
                    return Err(ExportError::Smooth(
                        "RIFE wrote a frame in another format or size".into(),
                    ));
                }
                (*f).colorspace = ffi::AVCOL_SPC_RGB;
                (*f).color_range = ffi::AVCOL_RANGE_JPEG;
                (*f).pts = self.fed;
            }
            self.blend.push(Some(frame))?;
            self.fed += 1;
            self.drain(output)?;
        }
    }

    /// Runs RIFE on the chunk and blends its frames. With `keep_last`, the last input frame
    /// stays as the frame before the next chunk.
    fn run_chunk(
        &mut self,
        output: &mut Output<'_>,
        cancel: &AtomicBool,
        keep_last: bool,
    ) -> Result<(), ExportError> {
        let frames = self.times.len();
        if frames > 0 {
            let count = self.inputs;
            let made = SUBFRAMES * count;
            self.run_rife(made, frames, output, cancel)?;
            self.pending.extend(self.times.drain(..));
            // RIFE output `i` (file `i + 1`) is at input time `i / 4`: inputs 1 to 4 * frames
            // end at each output frame of the chunk. The decoder works on several files at
            // once and gives the frames in order.
            for i in 1..=SUBFRAMES * frames {
                if i % 16 == 0 && cancel.load(Ordering::Relaxed) {
                    return Err(ExportError::Cancelled);
                }
                let path = self.output.join(format!("{:08}.png", i + 1));
                self.send_png(Some(&path), output)?;
                let _ = std::fs::remove_file(&path);
            }
            self.send_png(None, output)?;
            // SAFETY: the decoder is drained; the flush makes it take packets again.
            unsafe { ffi::avcodec_flush_buffers(self.png.0) };
            for entry in std::fs::read_dir(&self.output).map_err(|e| io_error(&self.output, e))? {
                let path = entry.map_err(|e| io_error(&self.output, e))?.path();
                std::fs::remove_file(&path).map_err(|e| io_error(&path, e))?;
            }
        }
        let last = self.inputs;
        for index in 0..last {
            if keep_last && index + 1 == last {
                let from = self.input_file(index);
                let to = self.input_file(0);
                if index > 0 {
                    std::fs::rename(&from, &to).map_err(|e| io_error(&from, e))?;
                }
            } else {
                let path = self.input_file(index);
                std::fs::remove_file(&path).map_err(|e| io_error(&path, e))?;
            }
        }
        self.inputs = if keep_last && last > 0 { 1 } else { 0 };
        Ok(())
    }

    /// Runs RIFE on the input folder for `made` output files. Reports progress for the
    /// `frames` output frames of the chunk. Kills RIFE when `cancel` becomes true.
    fn run_rife(
        &self,
        made: usize,
        frames: usize,
        output: &Output<'_>,
        cancel: &AtomicBool,
    ) -> Result<(), ExportError> {
        let log_path = self.temp.0.join("rife.log");
        let log = File::create(&log_path).map_err(|e| io_error(&log_path, e))?;
        let exe = self.rife.join(RIFE_EXE);
        let child = Command::new(&exe)
            .current_dir(&self.rife)
            .arg("-i")
            .arg(&self.input)
            .arg("-o")
            .arg(&self.output)
            .args([
                "-m",
                RIFE_MODEL,
                "-n",
                &made.to_string(),
                "-j",
                RIFE_THREADS,
            ])
            .args(["-f", "%08d.png"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
            .spawn()
            .map_err(|e| ExportError::Smooth(format!("cannot start {}: {e}", exe.display())))?;
        let mut helper = Helper(child);
        let mut counted = Instant::now();
        let status = loop {
            if cancel.load(Ordering::Relaxed) {
                // The process takes about 0.6 s to end (GPU teardown). Delete the frame files
                // in that time; the caller deletes the rest of the folder.
                let _ = helper.0.kill();
                for dir in [&self.input, &self.output] {
                    if let Ok(entries) = std::fs::read_dir(dir) {
                        for entry in entries.flatten() {
                            let _ = std::fs::remove_file(entry.path());
                        }
                    }
                }
                let _ = helper.0.wait();
                return Err(ExportError::Cancelled);
            }
            match helper.0.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(err) => return Err(ExportError::Smooth(format!("wait for RIFE: {err}"))),
            }
            if counted.elapsed() >= PROGRESS_EVERY {
                counted = Instant::now();
                let done = std::fs::read_dir(&self.output).map_or(0, |d| d.count());
                output.report(frames as f64 * 0.9 * done as f64 / made as f64);
            }
            std::thread::sleep(POLL);
        };
        if !status.success() {
            let text = std::fs::read_to_string(&log_path).unwrap_or_default();
            let tail: String = text.lines().rev().take(3).collect::<Vec<_>>().join(" | ");
            return Err(ExportError::Smooth(format!(
                "rife-ncnn-vulkan ended with {status}: {tail}"
            )));
        }
        Ok(())
    }
}
