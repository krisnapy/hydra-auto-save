// Run with Bun and Playwright installed. Simulates Tauri IPC, never touches real saves.
import { strict as assert } from "node:assert";
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || "playwright");
const server = Bun.serve({hostname:"127.0.0.1",port:0,fetch(req){
  const file = new URL(req.url).pathname.slice(1) || "index.html";
  return ["index.html","main.js","saves.js","style.css","library.js","metadata.js","logo.png","summit.svg","orbit.svg","city.svg"].includes(file) ?
    new Response(Bun.file(new URL("../frontend/"+file, import.meta.url))) : new Response("",{status:404});
}});
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM_PATH});
try {
  const page=await browser.newPage({userAgent:"Linux",viewport:{width:1080,height:740}});
  page.setDefaultTimeout(4000);
  const errors=[];
  page.on("pageerror",e=>errors.push(e.message));
  const artworkRequests = [];
  await page.route("https://shared.cloudflare.steamstatic.com/**", route => {
    artworkRequests.push(new URL(route.request().url()).pathname);
    return route.fulfill({contentType:"image/svg+xml",body:'<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"/>'});
  });

  await page.addInitScript(()=>{
    const calls=window.calls=[];
    let connected=false,hidden={};
    const metadataSources = {};
    const name="1780000000000-"+"a".repeat(64)+".aev";
    window.__TAURI__={core:{async invoke(action,args={}){
      calls.push([action,args]);
      if(action==="launcher_version")return "2.0.0-alpha.8";
      if(action==="check_update")return {server:"2.0.0-alpha.9",available:"2.0.0-alpha.9",checked_at:1780000000};
      if(action==="library")return {folders:[],files:{},hidden:args.action==="hide"?(hidden={pbz:"Phantom Blade Zero"}):hidden};
      if(action==="playtimes")return {pbz:{seconds:3750,sessions:5}};
      if(action==="metadata_setup"){
        const {provider,action:operation,id,secret} = args;
        if(operation==="save"){
          if(secret==="bad") throw new Error("Koneksi ditolak");
          metadataSources[provider] = id;
        }
        if(operation==="clear") delete metadataSources[provider];
        return {source:metadataSources[provider]?"keyring":"none",id:metadataSources[provider],keyring_available:true};
      }
      if(action==="game_metadata")return {
        story_seconds:72000, completion_seconds:108000, igdb_configured:true,
        ...(args.title === "Phantom Blade Zero" ? {
          steam_app_id:4115450,
          description:"A martial arts action RPG.",
          cover:"https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/4115450/hashed/library_capsule.jpg",
          banner:"https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/4115450/hashed/library_hero.jpg"
        } : {})
      };
      if(action==="game_completion")return args.app === 4115450 ? {
        id:1234,main_seconds:64800,extras_seconds:90000,completion_seconds:122400
      } : null;
      if(action==="open_completion")return;
      if(action==="game_achievements"){
        if(args.app !== 4115450 || args.id !== "pbz") throw new Error("Wrong game");
        return {progress_available:true,items:[{
          id:"WIN",name:"First victory",description:"Win the first duel.",
          icon:"https://shared.steamstatic.com/community_assets/images/apps/4115450/first.jpg",
          unlocked:true,
        },{
          id:"SECRET",name:"Secret duel",description:"Find the hidden opponent.",
          hidden:true, unlocked:false,
        }]};
      }
      if(action==="sessions")return {};
      if(action==="runtime_hint")return true;
      if(action==="play")return {running:true,message:"Playing"};
      if(action==="scan_save_locations")return {supported:true,games:[{
        title:"Phantom Blade Zero",store:"Lokal",installation:"/mnt/DATA/Phantom Blade Zero",steam_app_id:48000,
        launch:{id:"pbz",mangohud:true,hud_modes:["fps","fps,ram"],save_checks:["/PBZ/ProjectPBZ/Saved/SaveGames/Steam"],choices:[{executable:"PBZ.exe",runner:"UMU",key:"play",path:"/mnt/DATA/Phantom Blade Zero/PBZ.exe",prefix:"/prefix",runtime:true}]},
        result:{state:"ready",locations:[{source:"candidate",directory:"/prefix/ProjectPBZ/SaveGames"}]}
      },...["The Witcher 3: Wild Hunt","Elden Ring","Hades II"].map(title=>({title,store:"Steam",result:{state:"unknown"}}))]};
      if(action==="saves")switch(args.action){
        case "settings":return {connected,folder:"/game-backups"};
        case "drivePath":return "OneDrive/Apps/Aether";
        case "history":return {cloudPrefix:"Aether-local-test-",names:[name],pending:[]};
        case "backup":return "Backup lokal tersimpan.";
        case "restore":return "Dipulihkan";
        case "connect":return {url:"https://www.microsoft.com/link",code:"TEST",wait:0.2};
        case "poll":connected=true;return {account:"test"};
        case "cloud":return [name];
      }
      throw new Error("Unexpected "+action+" "+args.action);
    }}};
  });
  await page.goto(server.url.toString());
  const click=s=>page.getByRole("button",{name:s,exact:true}).click();
  await page.locator(".tile").first().waitFor();
  await page.locator('.tile img[src*="/4115450/hashed/library_capsule.jpg"]').waitFor();
  await page.locator('#heroArt img[src*="/4115450/hashed/library_hero.jpg"]').waitFor();
  if (process.env.PREVIEW) await page.screenshot({path:"/private/tmp/aether-library.png"});
  await page.keyboard.press("Control+k");
  await page.keyboard.type("unknown");
  await click("Hapus filter");
  await page.locator("#filter").selectOption("missing");
  assert.equal(await page.locator(".tile").count(),3);
  await page.locator("#order").selectOption("title");
  assert.equal(await page.locator(".tile strong").first().textContent(),"Elden Ring");
  await page.locator("#order").selectOption("recent");
  await page.locator("#filter").selectOption("all");
  await page.setViewportSize({width:420,height:520});
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=420));
  await page.setViewportSize({width:1080,height:740});
  await click("Achievement");
  await click("Buka pustaka");
  await click("Pengaturan");
  await page.locator("#metadataSettings summary").click();
  const igdbForm = page.locator('[data-provider="igdb"]');
  assert.equal(await page.locator('[data-provider="steam"]').count(),0);
  await igdbForm.getByText("Belum dikonfigurasi.",{exact:true}).waitFor();
  await igdbForm.getByLabel("Client ID",{exact:true}).fill("testClient");
  await igdbForm.getByLabel("Client Secret",{exact:true}).fill("testSecret");
  await click("Simpan IGDB");
  await igdbForm.getByText("Tersimpan di keyring.",{exact:false}).waitFor();
  await igdbForm.getByLabel("Client ID",{exact:true}).fill("testClient");
  await igdbForm.getByLabel("Client Secret",{exact:true}).fill("bad");
  await click("Simpan IGDB");
  await igdbForm.getByText("Koneksi ditolak",{exact:false}).waitFor();
  await page.locator("#checkUpdate").click();
  await page.getByText(/Server 2.0.0-alpha.9/).waitFor();
  await click("Pustaka");
  await click("Detail game");
  await page.getByText("1 jam 2 mnt",{exact:true}).waitFor();
  await page.locator(".stats").getByText("18 jam",{exact:true}).waitFor();

  await page.getByText("A martial arts action RPG.").waitFor();
  await page.getByText("Sumber HowLongToBeat").waitFor();
  await page.getByText("25 jam",{exact:true}).waitFor();
  await click("Buka HowLongToBeat");
  const settings = page.getByRole("dialog",{name:"Pengaturan game"});
  assert.equal(await settings.isVisible(),false);
  assert.equal(await page.getByLabel("Runner",{exact:true}).isVisible(),false);
  await page.setViewportSize({width:420,height:520});
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=420));
  await page.setViewportSize({width:1080,height:740});
  const unlocked = page.locator(".achievement-row").filter({hasText:"First victory"});
  await unlocked.getByText("Win the first duel.", {exact:true}).waitFor();
  await unlocked.getByText("Terbuka", {exact:true}).waitFor();
  assert.equal(await unlocked.locator("img").count(),1);
  assert.equal(await page.locator(".achievement-list input").count(),0);
  await page.getByText("1 / 2",{exact:true}).waitFor();
  const secret = page.getByText("Achievement tersembunyi",{exact:true});
  await secret.waitFor();
  await click("Tampilkan spoiler achievement");
  await page.getByText("Secret duel",{exact:true}).waitFor();
  await page.getByText("Find the hidden opponent.",{exact:true}).waitFor();
  await click("Tampilkan spoiler achievement");
  await secret.waitFor();
  await page.getByText("Milestone Aether",{exact:true}).click();
  await page.getByText("Bermain 1 jam · Terbuka",{exact:true}).waitFor();
  if (process.env.PREVIEW) {
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({path:"/private/tmp/aether-detail.png"});
  }
  await click("Pengaturan game");
  await settings.getByLabel("Runner",{exact:true}).waitFor();
  await page.locator(".overlay-panel summary").click();
  await page.getByLabel("Overlay saat bermain").selectOption("2");
  await page.getByLabel("Posisi").selectOption("bottom-right");
  await page.keyboard.press("Escape");
  await page.locator("#scan").click();
  await click("Pengaturan game");
  await page.locator(".overlay-panel summary").filter({hasText:"Lengkap"}).waitFor();
  await settings.getByRole("button",{name:"Tutup",exact:true}).click();
  await click("Kembali");
  await page.locator("#start").click();
  await click("Pasang dan mainkan");
  await page.locator("#recent .shortcut").waitFor();
  assert(await page.locator("#start").isDisabled());
  await page.locator(".save-panel summary").click();
  await click("Backup sekarang");
  await click("Pulihkan");
  await page.locator("#restoreDialog button[value=no]").click();
  assert.equal(await page.evaluate(()=>calls.some(([,v])=>v.action==="restore")),false);
  await click("Pulihkan");
  await click("Pulihkan di sini");
  await page.getByText("Dipulihkan",{exact:true}).waitFor();
  await click("Backup");
  await click("Hubungkan OneDrive");
  await page.getByText("Putuskan koneksi").waitFor();
  await page.locator(".backupItem").first().click();
  await click("Lihat versi OneDrive");
  await page.getByText("Sudah di lokal").waitFor();
  await click("Backup");
  await click("Lihat lokasi OneDrive");
  await page.getByText("OneDrive/Apps/Aether",{exact:true}).waitFor();
  await page.locator(".backupItem").first().click();
  await page.getByText(/^Aether-local-test-/).waitFor();
  await click("Tambah game");
  await page.locator("#gameTitle").fill("Other");
  await page.locator("#gameFile").fill("/mnt/game.exe");
  await click("Tambahkan");
  await page.locator(".tile").first().click();
  await click("Pengaturan game");
  await settings.getByText("Hapus dari pustaka").click();
  await page.locator("#removeDialog button[value=yes]").click();
  await click("Kelola pustaka");
  await click("Tampilkan kembali");
  await page.locator("#closeManager").click();
  await click("Pengaturan");
  await click("Hapus IGDB");
  await igdbForm.getByText("Belum dikonfigurasi.").waitFor();
  await click("Pustaka");
  await click("Detail game");
  await page.locator(".stats").getByText("18 jam",{exact:true}).waitFor();
  const calls=await page.evaluate(()=>window.calls);
  const pbzMetadata = calls.filter(([action, args]) => action === "game_metadata" && args.title === "Phantom Blade Zero");
  assert(pbzMetadata.length > 0 && pbzMetadata.every(([, args]) => args.app === null));
  assert(!artworkRequests.some(path => path.includes("/steam/apps/48000/")));
  assert(calls.some(([k,v])=>k==="play" && v.preventIdle && v.trayOnPlay && v.autoRuntime && v.approveVc && v.overlay===2 && v.position==="bottom-right"));
  assert(calls.some(([k,v])=>k==="open_completion" && v.title==="Phantom Blade Zero" && v.id===1234));
  assert(calls.some(([k,v])=>k==="check_update" && v.manual));
  assert(calls.some(([,v])=>v.action==="restore"&&v.path==="/prefix/ProjectPBZ/SaveGames"));
  for(const op of ["add","hide","show"])assert(calls.some(([k,v])=>k==="library"&&v.action===op));
  await click("Kembali");
  await page.getByRole("button",{name:/Elden Ring/}).click();
  await page.getByText("Sumber IGDB").waitFor();
  await page.locator(".stats").getByText("20 jam",{exact:true}).waitFor();
  await page.reload();
  await click("Detail game");

  await unlocked.getByText("Terbuka", {exact:true}).waitFor();
  assert.deepEqual(errors,[]);
  console.log("Desktop smoke passed");
}finally{await browser.close();server.stop();}
