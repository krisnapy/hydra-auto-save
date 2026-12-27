import assert from "node:assert/strict";
import test from "node:test";
import worker from "./worker.mjs";

test("proxy authorizes only Aether queries and caches the upstream result", async t => {
  const stored = new Map();
  const upstream = [];
  const allowances = {client: true, upstream: true};
  t.mock.method(globalThis, "fetch", async (url, options) => {
    upstream.push(url);
    if (url === "https://id.twitch.tv/oauth2/token") {
      assert.equal(options.body.get("grant_type"), "client_credentials");
      assert.equal(options.body.get("client_secret"), "server-secret");
      return Response.json({access_token: "server-token", expires_in: 3600});
    }
    assert.equal(options.headers.Authorization, "Bearer server-token");
    assert.equal(options.headers["Client-ID"], "server-id");
    return Response.json(url.endsWith("/games")
      ? [{name: "The Witcher 3: Wild Hunt", id: 1942}]
      : [{hastily: 180000, normally: 360000, completely: 576000}]);
  });
  globalThis.caches = {default: {
    match: async key => stored.get(key)?.clone(),
    put: async (key, response) => { stored.set(key, response); },
  }};
  t.after(() => delete globalThis.caches);
  const env = {
    IGDB_CLIENT_ID: "server-id",
    IGDB_CLIENT_SECRET: "server-secret",
    CLIENT_RATE: {limit: async () => ({success: allowances.client})},
    UPSTREAM_RATE: {limit: async () => ({success: allowances.upstream})},
  };
  const invoke = (path, body) => worker.fetch(new Request(`https://proxy.test/v4/${path}`, {
    method: "POST", body,
  }), env, {waitUntil() {}});
  const search = 'search "The Witcher 3: Wild Hunt"; fields name,summary,cover.image_id,artworks.image_id,screenshots.image_id; limit 20;';
  const times = "fields hastily,normally,completely; where game_id = 1942; limit 1;";
  assert.equal((await invoke("covers", search)).status, 404);
  assert.equal((await invoke("games", search + " fields *;")).status, 400);
  assert.equal((await invoke("games", search.replace('The Witcher 3: Wild Hunt', 'Injected"; fields *; search "'))).status, 400);
  assert.equal((await invoke("games", "x".repeat(1025))).status, 400);
  assert.equal(upstream.length, 0);

  assert.equal((await (await invoke("games", search)).json())[0].id, 1942);
  assert.equal((await (await invoke("game_time_to_beats", times)).json())[0].normally, 360000);
  assert.equal(upstream.length, 3);
  allowances.upstream = false;
  assert.equal((await invoke("game_time_to_beats", times)).status, 200);
  assert.equal((await invoke("game_time_to_beats", times.replace("1942", "42"))).status, 429);
  allowances.client = false;
  assert.equal((await invoke("game_time_to_beats", times)).status, 429);
  assert.equal(upstream.length, 3);
});
