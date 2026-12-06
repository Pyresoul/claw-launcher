import { describe, expect, it } from "vitest";
import { createRequester } from "./requests";

const flush = () => new Promise((r) => setTimeout(r, 0));

describe("createRequester", () => {
  it("requests_each_id_once_while_pending_and_after", async () => {
    let calls = 0;
    const got: Record<string, number> = {};
    const r = createRequester(async (id: string) => (calls++, id.length), (id, v) => (got[id] = v));
    r.request("abc");
    r.request("abc");
    await flush();
    r.request("abc");
    expect(calls).toBe(1);
    expect(got.abc).toBe(3);
  });

  it("failed_request_can_be_retried", async () => {
    let calls = 0;
    const r = createRequester(async () => {
      calls++;
      throw new Error("offline");
    }, () => {});
    r.request("x");
    await flush();
    r.request("x");
    await flush();
    expect(calls).toBe(2);
  });

  it("forget_allows_a_fresh_request", async () => {
    let calls = 0;
    const r = createRequester(async () => ++calls, () => {});
    r.request("x");
    await flush();
    r.forget("x");
    r.request("x");
    await flush();
    expect(calls).toBe(2);
  });
});
