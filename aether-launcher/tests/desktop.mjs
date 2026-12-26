// Run with Bun and Playwright installed. Simulates Tauri IPC, never touches real saves.
import { strict as assert } from "node:assert";
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || "playwright");
const server = Bun.serve({hostname:"127.0.0.1",port:0,fetch(req){
  const file = new URL(req.url).pathname.slice(1) || "index.html";
  return ["index.html","main.js","saves.js","style.css"].includes(file) ?
    new Response(Bun.file(new URL("../frontend/"+file, import.meta.url))) : new Response("",{status:404});
}});
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM_PATH});
try {
  const page=await browser.newPage({userAgent:"Linux",viewport:{width:1080,height:740}});
  page.setDefaultTimeout(4000);
  const errors=[];
  page.on("pageerror",e=>errors.push(e.message));
  await page.addInitScript(()=>{
    const calls=window.calls=[];
    let connected=false;
    const name="1780000000000-"+"a".repeat(64)+".aev";
    window.__TAURI__={core:{async invoke(action,args={}){
      calls.push([action,args]);
      if(action==="launcher_version")return "2.0.0-alpha.8";
      if(action==="check_update")return {server:"2.0.0-alpha.9",available:"2.0.0-alpha.9",checked_at:1780000000};
      if(action==="library")return {folders:[],files:{},hidden:args.action==="hide"?{pbz:"Phantom Blade Zero"}:{}};
      if(action==="sessions")return {};
      if(action==="runtime_hint")return true;
      if(action==="play")return {running:false,message:"Done"};
      if(action==="scan_save_locations")return {supported:true,games:[{
        title:"Phantom Blade Zero",store:"Lokal",installation:"/mnt/DATA/Phantom Blade Zero",
        launch:{id:"pbz",mangohud:true,hud_modes:["fps","fps,ram"],save_checks:["/PBZ/ProjectPBZ/Saved/SaveGames/Steam"],choices:[{executable:"PBZ.exe",runner:"UMU",key:"play",path:"/mnt/DATA/Phantom Blade Zero/PBZ.exe",prefix:"/prefix",runtime:true}]},
        result:{state:"ready",locations:[{source:"candidate",directory:"/prefix/ProjectPBZ/SaveGames"}]}
      }]};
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
  const click=s=>page.getByText(s,{exact:true}).click();
  await page.locator("#checkUpdate").click();
  await page.getByText(/Server 2.0.0-alpha.9/).waitFor();
  await page.locator(".overlay-panel summary").click();
  await page.getByLabel("Overlay saat bermain").selectOption("2");
  await page.getByLabel("Posisi").selectOption("bottom-right");
  await page.locator("#scan").click();
  await page.locator(".overlay-panel summary").filter({hasText:"Lengkap"}).waitFor();
  await page.locator(".play").click();
  await click("Pasang dan mainkan");
  await click("Backup dan pemulihan");
  await click("Backup sekarang");
  await click("Pulihkan");
  await page.locator("#restoreDialog button[value=no]").click();
  assert.equal(await page.evaluate(()=>calls.some(([,v])=>v.action==="restore")),false);
  await click("Pulihkan");
  await click("Pulihkan di sini");
  await page.getByText("Dipulihkan",{exact:true}).waitFor();
  await page.locator("#saveSettings summary").click();
  await click("Hubungkan OneDrive");
  await click("Lihat versi OneDrive");
  await page.getByText("Sudah di lokal").waitFor();
  await click("Lihat lokasi OneDrive");
  await page.getByText("OneDrive/Apps/Aether",{exact:true}).waitFor();
  await page.getByText(/^Aether-local-test-/).waitFor();
  await page.locator("#libraryManager summary").click();
  await page.locator("#gameTitle").fill("Other");
  await page.locator("#gameFile").fill("/mnt/game.exe");
  await click("Tambahkan");
  await page.locator("#results").getByText("Hapus dari pustaka").click();
  await page.locator("#removeDialog button[value=yes]").click();
  await click("Tampilkan kembali");
  const calls=await page.evaluate(()=>window.calls);
  assert(calls.some(([k,v])=>k==="play" && v.preventIdle && v.trayOnPlay && v.autoRuntime && v.approveVc && v.overlay===2 && v.position==="bottom-right"));
  assert(calls.some(([k,v])=>k==="check_update" && v.manual));
  assert(calls.some(([,v])=>v.action==="restore"&&v.path==="/prefix/ProjectPBZ/SaveGames"));
  for(const op of ["add","hide","show"])assert(calls.some(([k,v])=>k==="library"&&v.action===op));
  assert.deepEqual(errors,[]);
  console.log("Desktop smoke passed");
}finally{await browser.close();server.stop();}
