import {artwork, duration, onPlaytime, timeFor} from "./metadata.js";
const icons = {
  grid: "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
  cup: "M6 3h12v5a6 6 0 0 1-12 0z M6 5H2q0 7 5 6 M18 5h4q0 7-5 6 M12 14v6 M8 21h8",
  cloud: "M7 19a5 5 0 0 1-1-10 6.5 6.5 0 0 1 12.5 1A4.5 4.5 0 0 1 18 19Z",
  settings: "M2 6h4m4 0h12 M2 12h12m4 0h4 M2 18h5m4 0h11 M6 4h4v4H6z M14 10h4v4h-4z M7 16h4v4H7z",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6",
  plus: "M12 5v14M5 12h14",
  refresh: "M21 4v6h-6M3 20v-6h6M4 9a8.5 8.5 0 0 1 16-1M20 15a8.5 8.5 0 0 1-16 1",
  play: "M6 4v16l14-8z",
  arrow: "M5 12h14m-6-6 6 6-6 6",
  back: "M21 12H3l7-7M3 12l7 7",
};
const $ = id => document.getElementById(id);
const key = g => g.launch?.id || g.installation || g.title;
const ready = g => g.result.state === "ready";

export function libraryView(render) {
  for (const el of document.querySelectorAll("[data-icon]")) {
    el.insertAdjacentHTML("afterbegin", '<svg width="18" height="18" viewBox="0 0 24 24" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" fill="none" aria-hidden="true"><path d="'+icons[el.dataset.icon]+'"/></svg>');
  }
  let games = [], selected, featured, page = "library", from = "library";
  const scenes = new WeakMap();
  const active = new Set();
  const history = localStorage.getItem("played")?.split(",") || [];
  function navigate(next) {
    page = next;
    for (const el of document.querySelectorAll(".view")) el.hidden = el.id !== page;
    for (const el of document.querySelectorAll("nav button")) {
      if (el.dataset.page === (page === "details" ? from : page)) el.setAttribute("aria-current","page");
      else el.removeAttribute("aria-current");
    }
    if (page === "backup") $("saveSettings").open = true;
    window.scrollTo(0,0);
  }
  for (const el of document.querySelectorAll("[data-page]")) el.onclick = () => navigate(el.dataset.page);
  $("back").onclick = () => navigate(from);
  function open(game, source = "library") {
    from = source;
    if (selected !== game) {
      selected = game;
      render(game);
    }
    navigate("details");
    if (source === "achievements") {
      const panel = $("results").querySelector(".achievement-list");
      if (panel) {
        panel.open = true;
        panel.scrollIntoView({block:"nearest"});
      }
    }
    const panel = $("results").querySelector(".save-panel");
    if (source === "backup" && panel) {
      panel.open = true;
      panel.scrollIntoView({block:"nearest"});
    }
  }
  $("detail").onclick = () => open(featured);
  $("start").onclick = () => {
    open(featured);
    $("results").querySelector(".play")?.click();
  };
  function item(g, type) {
    const btn = document.createElement("button");
    btn.className = type;
    const art = document.createElement("span");
    art.className = "art scene" + scenes.get(g);
    btn.title = g.title;
    const title = document.createElement("strong");
    title.textContent = g.title;
    btn.append(art);
    const content = type === "tile" ? document.createElement("span") : btn;
    if (type === "tile") {
      content.className = "tile-content";
      btn.append(content);
      const arrow = document.createElement("span");
      arrow.className = "tile-arrow";
      arrow.setAttribute("aria-hidden","true");
      arrow.textContent = "↗";
      art.append(arrow);
    }
    content.append(title);
    artwork(g, art, "cover", true);
    if (type === "tile" || type === "backupItem") {
      const label = document.createElement("small");
      const candidate = ready(g) && g.result.locations.every(l => l.source === "candidate");
      label.textContent = candidate ? "Kandidat lokasi save" : ready(g) ? "Lokasi save ditemukan" : "Cek lokasi save";
      if (ready(g) && !candidate) label.className = "found";
      content.append(label);
      const seconds = timeFor(g);
      if (type === "tile" && seconds > 0) {
        const time = document.createElement("small");
        time.className = "tile-time";
        time.textContent = duration(seconds) + " di Aether";
        content.append(time);
      }
    }
    btn.onclick = () => open(g, type === "backupItem" ? "backup" : type === "achievementItem" ? "achievements" : "library");
    return btn;
  }
  function draw() {
    const q = $("search").value.trim().toLowerCase();
    const filter = $("filter").value;
    const list = games.filter(g => g.title.toLowerCase().includes(q) &&
      (filter === "all" || ready(g) === (filter === "ready")));
    if ($("order").value === "title") list.sort((a,b) => a.title.localeCompare(b.title));
    else {
      const rank = g => history.includes(key(g)) ? history.indexOf(key(g)) : Infinity;
      list.sort((a,b) => rank(a)-rank(b));
    }
    $("hero").hidden = !!q || filter !== "all" || !list.length;
    $("count").textContent = list.length + " game";
    $("noMatch").hidden = !games.length || !!list.length;
    $("tiles").replaceChildren(...list.map(g => item(g,"tile")));
  }
  function syncPlay() {
    const running = active.has(featured?.launch?.id);
    $("start").disabled = running;
    $("start").lastChild.textContent = running ? "Berjalan…" : "Mainkan";
  }
  function overview() {
    const recent = history.map(id => games.find(g => key(g) === id)).filter(Boolean);
    $("recent").hidden = !recent.length;
    $("recent").querySelector("div").replaceChildren(...recent.slice(0,4).map(g => item(g,"shortcut")));
    featured = recent[0] || games[0];
    if (featured) {
      syncPlay();
      artwork(featured, $("heroArt"), "banner");
      $("highlight").textContent = recent.length ? "Lanjutkan bermain" : "Dari koleksimu";
      $("featured").textContent = featured.title;
      $("origin").textContent = featured.store;
      $("start").hidden = !featured.launch?.choices.length;
    }
    draw();
  }
  $("filter").onchange = $("order").onchange = draw;
  $("search").oninput = () => { navigate("library"); draw(); };
  $("clear").onclick = () => { $("search").value = ""; $("filter").value = "all"; draw(); };
  document.addEventListener("keydown", e => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k" && !document.querySelector("dialog[open]")) {
      e.preventDefault();
      $("search").focus();
      $("search").select();
    }
  });
  function secondaryLists() {
    $("backupGames").replaceChildren(...games.map(g => item(g,"backupItem")));
    const steam = games.filter(g => g.steam_app_id);
    $("achievementGames").replaceChildren(...steam.map(g => item(g,"achievementItem")));
    if (!games.length) $("backupGames").textContent = "Belum ada game terdeteksi.";
    if (!steam.length) $("achievementGames").textContent = "Belum ada game dengan App ID Steam.";
  }
  onPlaytime(draw);
  return {
    navigate,
    refreshMetadata() {
      selected = undefined;
      overview();
      secondaryLists();
    },
    refreshArtwork(game) {
      if (game === featured) artwork(game, $("heroArt"), "banner");
      draw();
    },
    session(id, running) {
      if (running) active.add(id);
      else active.delete(id);
      if (featured?.launch?.id === id) syncPlay();
    },
    played(id) {
      if (history.includes(id)) history.splice(history.indexOf(id),1);
      history.unshift(id);
      history.length = Math.min(history.length,20);
      localStorage.setItem("played", history.join(","));
      overview();
    },
    update(data) {
      games = data;
      games.forEach((g,i) => scenes.set(g,i % 6));
      if (selected) {
        selected = games.find(g => key(g) === key(selected));
        render(selected);
        if (!selected && page === "details") navigate("library");
      }
      overview();
      secondaryLists();
    }
  };
}
