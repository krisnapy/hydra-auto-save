const gamesQuery = /^search "[^"\\\x00-\x1f]{1,200}"; fields name,summary,cover\.image_id,artworks\.image_id,screenshots\.image_id; limit 20;$/u;
const timesQuery = /^fields hastily,normally,completely; where game_id = [1-9][0-9]{0,15}; limit 1;$/u;
let token;
let pendingToken;

function error(status) {
  return Response.json({error: status}, {status, headers: {"Cache-Control": "no-store"}});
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

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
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
