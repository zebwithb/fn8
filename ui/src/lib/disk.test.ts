// The bar of a low or full drive (WP-MD2).

import { describe, expect, test } from "bun:test";

import { diskBar } from "./disk";
import statusFixture from "./fixtures/status.json";
import type { Status } from "./types";

const status = statusFixture as Status;
const withDisk = (state: "ok" | "low" | "full", free_bytes: number): Status => ({ ...status, disk: { state, free_bytes } });

describe("the bar Disk low and Disk full", () => {
  test("a drive with room, no recorder and an older recorder show no bar", () => {
    expect(diskBar(withDisk("ok", 412_300_000_000))).toBeNull();
    expect(diskBar(null)).toBeNull();
    expect(diskBar(undefined)).toBeNull();
    const { disk: _, ...old } = status;
    expect(diskBar(old as Status)).toBeNull();
  });

  test("low is a warning and full is an error, each with the free space in GB", () => {
    expect(diskBar(withDisk("low", 3_200_000_000))).toEqual({
      kind: "warning",
      title: "Disk low",
      detail: "3.2 GB",
      tip: "The clip folder has under 5 GB free, so free some space soon.",
    });
    expect(diskBar(withDisk("full", 412_000_000))).toMatchObject({ kind: "error", title: "Disk full", detail: "0.4 GB" });
  });
});
