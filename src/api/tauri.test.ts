import { describe, expect, it } from "vitest";
import { buildCsvAuditReport, buildPresetPlan, formatBytes } from "./tauri";
import type { ApplyResult } from "../types/metadata";

describe("WhatsMeta frontend utilities", () => {
  it("builds StripAllKeepIcc preset keeping ICC and wiping stealth/trailing/ADS", () => {
    const plan = buildPresetPlan("strip_all_keep_icc");
    expect(plan.keep_icc).toBe(true);
    expect(plan.strip_stealth_lsb).toBe(true);
    expect(plan.strip_trailing_bytes).toBe(true);
    expect(plan.strip_ntfs_ads).toBe(true);
  });

  it("builds StripStrictZero preset without ICC", () => {
    const plan = buildPresetPlan("strip_strict_zero");
    expect(plan.keep_icc).toBe(false);
    expect(plan.strip_stealth_lsb).toBe(true);
  });

  it("builds StripAiOnly preset targeting stealth LSB while leaving ADS off", () => {
    const plan = buildPresetPlan("strip_ai_only");
    expect(plan.strip_stealth_lsb).toBe(true);
    expect(plan.strip_ntfs_ads).toBe(false);
  });

  it("formats byte sizes accurately", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
  });

  it("escapes CSV audit report fields cleanly", () => {
    const rows: ApplyResult[] = [
      {
        source_path: 'C:\\temp\\"test",img.png',
        output_path: "C:\\temp\\test_clean.png",
        success: true,
        before_tag_count: 14,
        after_tag_count: 0,
        before_byte_size: 4000,
        after_byte_size: 1500,
        stealth_cleaned: true,
        ads_cleaned: true,
        warnings: [],
        error: null,
      },
    ];
    const csv = buildCsvAuditReport(rows);
    expect(csv).toContain('"C:\\temp\\""test"",img.png"');
    expect(csv).toContain(",14,0,4000,1500,true,true,");
  });
});
