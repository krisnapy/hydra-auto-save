const gamesQuery = /^search "[^"\\\x00-\x1f]{1,200}"; fields name,summary,cover\.image_id,artworks\.image_id,screenshots\.image_id; limit 20;$/u;
const timesQuery = /^fields hastily,normally,completely; where game_id = [1-9][0-9]{0,15}; limit 1;$/u;
let token;
let pendingToken;

function error(status, upstreamStatus, failure) {
  return Response.json({error: status, upstream_status: upstreamStatus, failure}, {
    status, headers: {"Cache-Control": "no-store"},
  });
}

async function accessToken(env) {
  if (token && token.expires > Date.now()) return token.value;
  pendingToken ??= (async () => {
    const response = await fetch("https://id.twitch.tv/oauth2/token", {
      method: "POST",
      body: new URLSearchParams({
        client_id: env.IGDB_CLIENT_ID,
        client_secret: env.IGDB_CLIENT_SECRET,
        grant_type: "client_credentials",
      }),
      redirect: "error",
      signal: AbortSignal.timeout(3000),
    });
    if (!response.ok) throw new Error("IGDB authentication failed");
    const data = await response.json();
    if (typeof data.access_token !== "string" || !data.access_token || !(data.expires_in > 60)) {
      throw new Error("Invalid IGDB token response");
    }
    token = {value: data.access_token, expires: Date.now() + (data.expires_in - 60) * 1000};
    return token.value;
  })().finally(() => { pendingToken = undefined; });
  return pendingToken;
}

async function readQuery(request) {
  if (!request.body) return null;
  const reader = request.body.getReader();
  const bytes = new Uint8Array(1024);
  let length = 0;
  try {
    while (true) {
      const {value, done} = await reader.read();
      if (done) return new TextDecoder("utf-8", {fatal: true}).decode(bytes.subarray(0, length));
      if (length + value.length > bytes.length) {
        await reader.cancel();
        return null;
      }
      bytes.set(value, length);
      length += value.length;
    }
  } finally {
    reader.releaseLock();
  }
}

function normalized(title) {
  return title.normalize("NFC").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
}

function toSeconds(hours) {
  if (!Number.isFinite(hours) || hours <= 0 || hours > 10000) return null;
  return Math.max(1, Math.round(hours * 3600));
}

async function completion(request, url, env, ctx) {
  if (request.method !== "GET") return error(405);
  if (!env.APISH_KEY) return error(503);
  const [param, ...rest] = url.searchParams;
  if (param?.[0] !== "title" || rest.length) return error(400);
  const title = param[1].replace(/[®™©]/gu, "").trim();
  const key = normalized(title);
  if (!key || [...title].length > 200 || /[\x00-\x1f\x7f]/u.test(title)) return error(400);

  const client = request.headers.get("CF-Connecting-IP") || "unknown";
  if (!(await env.APISH_CLIENT_RATE.limit({key: client})).success) return error(429);
  const cacheKey = new URL(url.pathname, url.origin);
  cacheKey.searchParams.set("title", key);
  const cache = caches.default;
  const cached = await cache.match(cacheKey.href);
  if (cached) return cached;
  if (!(await env.UPSTREAM_RATE.limit({key: "apish"})).success) return error(429);

  const upstream = new URL("https://api.api.sh/howlongtobeat/v1/search");
  upstream.searchParams.set("q", title);
  upstream.searchParams.set("raw", "0");
  const response = await fetch(upstream, {
    headers: {"x-api-key": env.APISH_KEY, Accept: "application/json"},
    redirect: "manual",
    signal: AbortSignal.timeout(25000),
  }).catch(() => null);
  if (!response) return error(502, undefined, "upstream_connect");
  let estimate = null;
  if (response.status !== 404) {
    if (!response.ok) return error(response.status === 429 ? 429 : 502, response.status);
    const data = await response.json().catch(() => null);
    if (!Array.isArray(data?.items)) return error(502, undefined, "upstream_payload");
    const matches = data.items.filter(item => typeof item?.name === "string"
      && Number.isSafeInteger(item.id) && item.id > 0
      && normalized(item.name) === key);
    const game = matches[0];
    if (game && matches.every(item => item.id === game.id)) {
      const main_seconds = toSeconds(game.main_story_hours);
      const extras_seconds = toSeconds(game.main_extra_hours);
      const completion_seconds = toSeconds(game.completionist_hours);
      if (main_seconds || extras_seconds || completion_seconds) {
        estimate = {name: game.name, main_seconds, extras_seconds, completion_seconds};
      }
    }
  }
  const reply = Response.json(estimate, {
    headers: {"Cache-Control": estimate ? "public, max-age=86400" : "public, max-age=900"},
  });
  ctx.waitUntil(cache.put(cacheKey.href, reply.clone()).catch(() => {}));
  return reply;
}

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    if (url.pathname === "/v1/estimates") {
      return completion(request, url, env, ctx).catch(() => error(502, undefined, "worker_runtime"));
    }
    const resource = url.pathname === "/v4/games" ? gamesQuery
      : url.pathname === "/v4/game_time_to_beats" ? timesQuery : null;
    if (!resource || url.search) return error(404);
    if (request.method !== "POST") return error(405);
    if (!env.IGDB_CLIENT_ID || !env.IGDB_CLIENT_SECRET) return error(503);

    try {
      const query = await readQuery(request).catch(() => null);
      if (!query || /[\r\n]/u.test(query) || !resource.test(query)) return error(400);
      const client = request.headers.get("CF-Connecting-IP") || "unknown";
      const {success: clientAllowed} = await env.CLIENT_RATE.limit({key: client});
      if (!clientAllowed) return error(429);

      const cacheKey = new URL(url.pathname, url.origin);
      cacheKey.searchParams.set("query", query);
      const cache = caches.default;
      const cached = await cache.match(cacheKey.href);
      if (cached) return cached;

      const {success: upstreamAllowed} = await env.UPSTREAM_RATE.limit({key: "igdb"});
      if (!upstreamAllowed) return error(429);
      const response = await fetch(`https://api.igdb.com${url.pathname}`, {
        method: "POST",
        headers: {
          "Client-ID": env.IGDB_CLIENT_ID,
          Authorization: `Bearer ${await accessToken(env)}`,
          Accept: "application/json",
        },
        body: query,
        redirect: "error",
        signal: AbortSignal.timeout(3000),
      });
      if (response.status === 401) token = undefined;
      if (!response.ok) return error(response.status === 429 ? 429 : 502);
      const result = await response.json();
      if (!Array.isArray(result)) return error(502);
      const reply = Response.json(result, {
        headers: {"Cache-Control": result.length ? "public, max-age=86400" : "public, max-age=900"},
      });
      ctx.waitUntil(cache.put(cacheKey.href, reply.clone()).catch(() => {}));
      return reply;
    } catch {
      return error(502);
    }
  },
};
