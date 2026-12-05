//! A small FFmpeg filter graph: one `buffer` or `abuffer` source, a filter chain from a
//! description, and one sink. Used for the CUDA crop and scale, the `atempo` of a speed part,
//! and the color conversion and `tmix` blend of Smooth.

use std::ffi::{CStr, CString};
use std::ptr;

use rsmpeg::ffi;

use crate::ExportError;
use crate::av::{Frame, check, no_memory};

/// A configured filter graph. Freed on drop.
pub(crate) struct Graph {
    graph: *mut ffi::AVFilterGraph,
    src: *mut ffi::AVFilterContext,
    sink: *mut ffi::AVFilterContext,
}

impl Drop for Graph {
    fn drop(&mut self) {
        // SAFETY: the graph and its filters are owned by this value.
        unsafe { ffi::avfilter_graph_free(&raw mut self.graph) };
    }
}

fn filter(name: &'static CStr) -> Result<*const ffi::AVFilter, ExportError> {
    // SAFETY: valid C string; the lookup reads static filter tables.
    let f = unsafe { ffi::avfilter_get_by_name(name.as_ptr()) };
    if f.is_null() {
        Err(ExportError::ComponentNotFound(match name.to_bytes() {
            b"buffer" => "filter 'buffer'",
            b"abuffer" => "filter 'abuffer'",
            b"buffersink" => "filter 'buffersink'",
            _ => "filter 'abuffersink'",
        }))
    } else {
        Ok(f)
    }
}

/// One entry of the in/out list of `avfilter_graph_parse_ptr`.
///
/// # Safety
/// `ctx` must be a filter of the graph that the list is parsed into.
unsafe fn inout(
    name: &CStr,
    ctx: *mut ffi::AVFilterContext,
) -> Result<*mut ffi::AVFilterInOut, ExportError> {
    // SAFETY: returns an owned entry or null; the name is copied with `av_strdup`, which the
    // entry owns and `avfilter_inout_free` frees.
    unsafe {
        let entry = ffi::avfilter_inout_alloc();
        if entry.is_null() {
            return Err(no_memory("avfilter_inout_alloc"));
        }
        (*entry).name = ffi::av_strdup(name.as_ptr());
        (*entry).filter_ctx = ctx;
        (*entry).pad_idx = 0;
        (*entry).next = ptr::null_mut();
        if (*entry).name.is_null() {
            let mut entry = entry;
            ffi::avfilter_inout_free(&raw mut entry);
            return Err(no_memory("av_strdup"));
        }
        Ok(entry)
    }
}

impl Graph {
    /// A graph from a `buffer` (`audio` false) or `abuffer` source with `source_args`, through
    /// the filters of `description`, to a sink. `hw_frames` is the CUDA frame pool of the
    /// input frames, or null for frames in memory.
    pub(crate) fn new(
        audio: bool,
        source_args: &str,
        hw_frames: *mut ffi::AVBufferRef,
        description: &str,
    ) -> Result<Graph, ExportError> {
        let (src_name, sink_name) = if audio {
            (c"abuffer", c"abuffersink")
        } else {
            (c"buffer", c"buffersink")
        };
        let src_filter = filter(src_name)?;
        let sink_filter = filter(sink_name)?;
        let args = CString::new(source_args)
            .map_err(|_| ExportError::InvalidJob("NUL in filter arguments".into()))?;
        let desc = CString::new(description)
            .map_err(|_| ExportError::InvalidJob("NUL in a filter description".into()))?;
        // SAFETY: returns an owned graph or null.
        let graph = unsafe { ffi::avfilter_graph_alloc() };
        if graph.is_null() {
            return Err(no_memory("avfilter_graph_alloc"));
        }
        let mut out = Graph {
            graph,
            src: ptr::null_mut(),
            sink: ptr::null_mut(),
        };
        // SAFETY: every filter context belongs to `out.graph`, which frees them. The source
        // parameters take their own reference to `hw_frames`. The in/out lists are freed on
        // every path after the parse.
        unsafe {
            out.src = ffi::avfilter_graph_alloc_filter(graph, src_filter, c"in".as_ptr());
            if out.src.is_null() {
                return Err(no_memory("avfilter_graph_alloc_filter"));
            }
            if !hw_frames.is_null() {
                let params = ffi::av_buffersrc_parameters_alloc();
                if params.is_null() {
                    return Err(no_memory("av_buffersrc_parameters_alloc"));
                }
                (*params).hw_frames_ctx = hw_frames;
                let ret = ffi::av_buffersrc_parameters_set(out.src, params);
                ffi::av_free(params.cast());
                check("av_buffersrc_parameters_set", ret)?;
            }
            check(
                "avfilter_init_str(buffer)",
                ffi::avfilter_init_str(out.src, args.as_ptr()),
            )?;
            check(
                "avfilter_graph_create_filter(buffersink)",
                ffi::avfilter_graph_create_filter(
                    &raw mut out.sink,
                    sink_filter,
                    c"out".as_ptr(),
                    ptr::null(),
                    ptr::null_mut(),
                    graph,
                ),
            )?;
            let mut outputs = inout(c"in", out.src)?;
            let mut inputs = match inout(c"out", out.sink) {
                Ok(inputs) => inputs,
                Err(err) => {
                    ffi::avfilter_inout_free(&raw mut outputs);
                    return Err(err);
                }
            };
            let ret = ffi::avfilter_graph_parse_ptr(
                graph,
                desc.as_ptr(),
                &raw mut inputs,
                &raw mut outputs,
                ptr::null_mut(),
            );
            ffi::avfilter_inout_free(&raw mut inputs);
            ffi::avfilter_inout_free(&raw mut outputs);
            check("avfilter_graph_parse_ptr", ret)?;
            check(
                "avfilter_graph_config",
                ffi::avfilter_graph_config(graph, ptr::null_mut()),
            )?;
        }
        Ok(out)
    }

    /// Sends `frame` into the graph (`None`: the end of the input).
    pub(crate) fn push(&mut self, frame: Option<Frame>) -> Result<(), ExportError> {
        let raw = frame.as_ref().map_or(ptr::null_mut(), |f| f.0);
        // SAFETY: the graph is configured; with no flags, the source moves the references of
        // the frame into the graph and leaves the frame empty. A null frame ends the input.
        check("av_buffersrc_add_frame_flags", unsafe {
            ffi::av_buffersrc_add_frame_flags(self.src, raw, 0)
        })?;
        Ok(())
    }

    /// The next frame that the graph has ready, or `None`.
    pub(crate) fn pull(&mut self) -> Result<Option<Frame>, ExportError> {
        let frame = Frame::new()?;
        // SAFETY: the graph is configured and `frame.0` is a valid, empty frame.
        let ret = unsafe { ffi::av_buffersink_get_frame(self.sink, frame.0) };
        if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
            return Ok(None);
        }
        check("av_buffersink_get_frame", ret)?;
        Ok(Some(frame))
    }
}
