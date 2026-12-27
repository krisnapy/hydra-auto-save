import assert from "node:assert/strict";

try {
  const base = new URL(process.env.AETHER_ESTIMATES_PROXY_URL);
  assert.equal(base.protocol, "https:");
  assert(!base.username && !base.password && !base.search && !base.hash);
  assert(["/", "/v1/estimates"].includes(base.pathname.replace(/\/+$/, "") || "/"),
    "Use the HTTPS Worker URL with no path or with /v1/estimates");
  const title = "The Witcher 3: Wild Hunt";
  const url = new URL("/v1/estimates", base);
  url.searchParams.set("title", title);
  const response = await fetch(url, {
    redirect: "error",
    signal: AbortSignal.timeout(35000),
  });
  if (!response.ok) {
    const failure = response.headers.get("content-type")?.includes("application/json")
      ? await response.json().catch(() => null) : null;
    if (response.status === 404 && failure?.error === 404) {
      assert.fail("The configured Worker has no /v1/estimates route. Deploy the current Worker source.");
    }
    const status = failure?.upstream_status;
    const upstream = Number.isInteger(status) && status >= 400 && status <= 599
      ? ` (upstream API.SH HTTP ${status})` : "";
    const stage = ["upstream_connect", "upstream_payload", "worker_runtime"].includes(failure?.failure)
      ? ` (${failure.failure})` : "";
    assert.fail(`API.SH proxy returned HTTP ${response.status}${upstream}${stage}`);
  }
  const estimate = await response.json();
  const normalized = name => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
  assert(typeof estimate?.name === "string" && normalized(estimate.name) === normalized(title),
    "The Witcher 3: Wild Hunt missing from the proxy response");
  const durations = {};
  for (const field of ["main_seconds", "extras_seconds", "completion_seconds"]) {
    assert(Number.isSafeInteger(estimate[field]) && estimate[field] > 0 && estimate[field] <= 36_000_000,
      `Missing or invalid ${field} for The Witcher 3: Wild Hunt`);
    durations[field] = estimate[field];
  }
  console.log("API.SH estimates: verified for The Witcher 3: Wild Hunt");
  console.log("The Witcher 3 durations (seconds)", JSON.stringify(durations));
} catch (error) {
  console.error("API.SH proxy verification failed.", error instanceof assert.AssertionError ? error.message : "");
  process.exitCode = 1;
}
