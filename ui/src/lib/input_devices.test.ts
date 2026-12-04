// WP-A5: the microphone list. The Rust contract test writes
// fixtures/input_devices.json from the Rust MockBackend; the browser mock
// answers with the same devices.

import { describe, expect, test } from "bun:test";

import inputDevices from "./fixtures/input_devices.json";
import { MockBackend } from "./mock";
import type { InputDevice } from "./types";

describe("input devices", () => {
  test("the Rust fixture has exactly the keys of InputDevice", () => {
    const keys: (keyof InputDevice)[] = ["id", "name", "is_default"];
    for (const device of inputDevices) {
      expect(Object.keys(device).sort()).toEqual([...keys].sort());
      expect(typeof device.id).toBe("string");
      expect(typeof device.name).toBe("string");
      expect(typeof device.is_default).toBe("boolean");
    }
  });

  test("the mock lists 3 devices, one default and one long Sonar name", async () => {
    const devices = await new MockBackend().listInputDevices();
    expect(devices.length).toBe(3);
    expect(devices.filter((d) => d.is_default).length).toBe(1);
    expect(devices.some((d) => d.name.startsWith("Sonar - ") && d.name.split(" ").length > 6)).toBe(true);
    expect(new Set(devices.map((d) => d.id)).size).toBe(3);
  });

  test("the mic-missing scenario saves a device that is not in the list", async () => {
    const mock = new MockBackend("mic-missing");
    const saved = (await mock.readConfig()).audio.microphone_device;
    const devices = await mock.listInputDevices();
    expect(saved).not.toBeNull();
    expect(devices.some((d) => d.id === saved)).toBe(false);
    expect((await new MockBackend().readConfig()).audio.microphone_device).toBeNull();
  });
});
