import React from "react";
import { createRoot } from "react-dom/client";
import { PersonalCloudBackup } from "../../integration/overlay/src/renderer/src/components/personal-cloud-backup";
import type { BackupSnapshot } from "../../module/controller.mjs";
import "./harness.css";

const gameId = "custom:visual-fixture";
const at = "2026-11-01T00:00:00+08:00";
const folder = "C:\\Users\\Player\\Saved Games\\Game Contoh\\Profil dengan nama panjang\\SaveData";
const version = (id: string, safety = false) => ({ id, createdAt: at, reason: "manual", safety, files: 10 });
const base: BackupSnapshot = {
  enabled: true, destination: "C:\\Users\\Player\\OneDrive\\Hydra Backups", backupDirectory: "C:\\Users\\Player\\OneDrive\\Hydra Backups\\HydraPersonalBackup\\pc-contoh\\game-contoh",
  ludusavi: "C:\\Hydra Personal Backup\\ludusavi.exe", retention: 10, deviceId: "pc-contoh",
  setup: { completed: true, games: [{ id: gameId, title: "Game Contoh", configured: true }] },
  storage: null, recovery: null, interrupted: [], operations: [],
  status: { status: "waiting" },
  roots: [{ id: "save-one", kind: "file", path: `${folder}\\slot-1.sav` }, { id: "save-two", kind: "file", path: `${folder}\\slot-2.sav` }],
  saveFolders: [{ rootId: "save-one", path: folder }], versions: [], activity: [],
};
const operation = (kind = "backup", phase = "copying", completed = 4, total = 10) => ({ id: "fixture-operation", kind, phase, completed, total, gameId, title: "Game Contoh", startedAt: at, updatedAt: at });
const scenario = new URLSearchParams(location.search).get("scenario") || "unconfigured";
const settingsView = new URLSearchParams(location.search).get("view") === "settings";
let current = structuredClone(base);
switch (scenario) {
  case "unconfigured": current.roots = []; current.saveFolders = []; current.status = { status: "setup" }; break;
  case "backing-up": current.status = { status: "preparing" }; current.operations = [operation()]; break;
  case "complete": current.status = { status: "complete" }; current.versions = [version("latest")]; current.lastOperation = { kind: "backup", gameId, status: "complete", at }; break;
  case "history": current.versions = [version("latest"), version("previous"), version("safety", true)]; break;
  case "restoring": current.versions = [version("latest"), version("safety", true)]; current.operations = [operation("restore", "restore-staging", 2, 4)]; break;
  case "error": current.status = { status: "failed", detail: "Ruang penyimpanan tidak cukup. Backup lama tetap dipertahankan." }; current.lastOperation = { kind: "backup", gameId, status: "failed", at, detail: current.status.detail }; break;
  default: throw new Error(`Skenario tidak dikenal: ${scenario}`);
}
current.activity = [{ at, gameId, status: current.status.status, detail: current.status.detail ?? "Data contoh untuk pengujian tampilan." }];
let cloudState = { account: undefined as import("../../module/cloud-sync.mjs").CloudSnapshot["account"], provider: "onedrive", clientId: "11111111-2222-3333-4444-555555555555", connected: false, autoRetention: false, retention: 10, login: null as null | { userCode: string; expiresAt: number; url: string }, pending: 0, uploaded: 0, uploading: false, error: "", notice: undefined as string | undefined, versions: [] as Array<{ name: string; modifiedAt: string; size: number }> };
const calls: Record<string, unknown>[] = [];
let profileState: import("../../module/profile-recovery.mjs").ProfileRecoverySnapshot = { profiles: [], sources: [], selection: null };
let pendingRestore: import("../../module/profile-restore-queue.mjs").ProfileRestoreStatus[] = [];
const snapshot = () => structuredClone(current);
const invoke = async (request: Record<string, unknown>) => {
  calls.push(request);
  if (request.gameId !== gameId && !(settingsView && request.gameId === undefined)) throw new Error("UI meminta game di luar fixture.");
  if (request.action === "profile-recovery") {
    if (request.command === "pending") return structuredClone(pendingRestore);
    if (request.command === "cancel-pending") {
      pendingRestore = pendingRestore.map(job => job.id === request.jobId ? { ...job, status: "cancelled" } : job);
      return structuredClone(pendingRestore);
    }
    if (request.command === "defer" && window.confirm("Antrekan pemulihan save?")) {
      pendingRestore = [{ id: "pending-restore", gameId, title: "Game Contoh", status: "waiting" }];
    }
    const oldSource = { token: "old-source", title: "Game Contoh · Profil sebelum install ulang", deviceId: "11111111-2222-3333-4444-555555555555", gameId, createdAt: at, ownership: cloudState.account?.matched ? "matched" as const : "legacy" as const, source: "local" as const, restorable: true };
    if (request.command === "local" || request.command === "onedrive") {
      const source = request.command === "onedrive" ? "onedrive" : "local";
      profileState = { selection: null, profiles: settingsView ? [{ token: "old-profile", deviceId: oldSource.deviceId, name: "PC lama", createdAt: at, source, gameCount: 2 }] : [], sources: settingsView ? [] : [{ ...oldSource, source }] };
    }
    if (request.command === "details") profileState = { ...profileState, profileToken: "old-profile", sources: [oldSource, { ...oldSource, token: "other-source", gameId: "steam:2", title: "Game lama lain", restorable: false }] };
    if (request.command === "profiles") profileState = { ...profileState, sources: [], selection: null, profileToken: undefined };
    if (request.command === "select") profileState.selection = { token: "selected-source", ownership: oldSource.ownership, gameId, title: "Game Contoh", targetTitle: "Game Contoh", sourceGameId: gameId, deviceId: "old-device", createdAt: at, hasSaveLocations: current.roots.length > 0, roots: scenario === "complete"
      ? current.roots.map(root => ({ id: root.id, kind: root.kind, files: 1, samples: ["."], target: root.path }))
      : [{ id: "old-folder", kind: "directory", files: 2, samples: ["slot.sav", "settings.json"], target: "" }, { id: "old-file", kind: "file", files: 1, samples: ["."], target: "" }] };
    if (request.command === "select" && new URLSearchParams(location.search).has("target-profiles")) {
      profileState.selection!.targetProfiles = ["200", "300"].map(name => ({ name, token: `target-${name}`, folder: `${folder}\\${name}` }));
    }
    if (request.command === "select" && new URLSearchParams(location.search).has("bulk-restore")) {
      const selection = profileState.selection!;
      const oldFolder = "C:\\Users\\OldPlayer\\OneDrive\\Dokumen\\The Witcher 3\\gamesaves";
      selection.sourceFolders = [{ token: "gamesaves", folder: oldFolder, files: 79, targetFolder: "" }];
      selection.roots = Array.from({ length: 79 }, (_, index) => ({
        id: `slot-${index}`, kind: "file", files: 1, samples: ["."], originalPath: `${oldFolder}\\slot-${index}.sav`, target: "",
      }));
    }
    if (request.command === "map-folder" && request.folderToken === "gamesaves") {
      const selection = profileState.selection!;
      selection.sourceFolders![0].targetFolder = folder;
      for (const root of selection.roots) root.target = `${folder}\\${root.id}.sav`;
    }
    if (request.command === "map") profileState.selection!.roots.find(r => r.id === request.rootId)!.target = request.rootId === "old-folder" ? "C:\\Users\\NewPlayer\\Saved Games\\Game Contoh" : "C:\\Users\\NewPlayer\\AppData\\Roaming\\Game Contoh\\profile.sav";
    if (request.command === "restore" && window.confirm("Simulasi pemulihan profil lama. Tidak ada file asli yang diganti.")) {
      current.versions = [version("old-profile-imported"), version("safety", true)];
      profileState.selection = null; profileState.notice = "Save dari profil lama berhasil dipulihkan. Backup sumber tetap tersimpan.";
    }
    return structuredClone(profileState);
  }
  if (request.action === "cloud") {
    if (request.command === "auto-retention") cloudState.autoRetention = request.enabled === true && window.confirm("Aktifkan retensi cloud otomatis?");
    if (request.command === "login") cloudState.login = { userCode: "ABCD-EFGH", expiresAt: Date.now() + 900000, url: "https://www.microsoft.com/link" };
    if (request.command === "disconnect") { cloudState.connected = false; cloudState.login = null; }
    if (request.command === "list") cloudState.versions = [{ name: "fixture-package.hpb", modifiedAt: at, size: 1024 }];
    if (request.command === "download") current.versions = [version("downloaded")];
    if (request.command === "optimize") {
      cloudState.notice = "Optimisasi cloud dibatalkan.";
      if (window.confirm("Simulasi: pindahkan versi lama ke Recycle Bin OneDrive? Tidak ada data asli.")) {
        current.operations = [operation("cloud-optimize", "optimization-cleaning", 1, 2)];
        await new Promise(resolve => setTimeout(resolve, 1200)); current.operations = [];
        cloudState.notice = "Optimisasi cloud selesai: 2 versi lama dipindahkan ke Recycle Bin OneDrive.";
      }
    }
    return structuredClone(cloudState);
  }
  if (request.action === "progress") return structuredClone({ operations: current.operations, lastOperation: current.lastOperation });
  if (request.action === "snapshot" || request.action === "open-save" || request.action === "open-backup") return snapshot();
  if (request.action === "optimize") {
    if (!window.confirm("Simulasi: kompresi backup lama? Tidak ada data asli.")) return { ...snapshot(), notice: "Optimisasi lokal dibatalkan." };
    current.operations = [operation("local-optimize", "optimization-compressing", 1, 2)];
    await new Promise(resolve => setTimeout(resolve, 1200)); current.operations = [];
    return { ...snapshot(), notice: "Optimisasi lokal selesai: 2 versi diproses, 5 MiB data dihemat." };
  }
  if (request.action === "backup" || request.action === "restore") {
    if (scenario === "error") throw new Error(current.status.detail);
    if (request.action === "restore" && !window.confirm("Simulasi konfirmasi pemulihan. Tidak ada file yang diganti.")) return snapshot();
    const restoring = request.action === "restore";
    current.operations = [operation(restoring ? "restore" : "backup", restoring ? "restore-staging" : "copying")];
    await new Promise(resolve => setTimeout(resolve, 1200));
    current.operations = [];
    current.status = { status: restoring ? "restored" : "complete" };
    current.versions = [version("latest"), version("previous"), version("safety", true)];
    current.lastOperation = { kind: restoring ? "restore" : "backup", gameId, status: "complete", at };
    return snapshot();
  }
  throw new Error(`Aksi fixture tidak didukung: ${request.action}`);
};
window.personalBackup = { invoke: invoke as typeof window.personalBackup.invoke };
Object.assign(window, { visualFixture: { calls, setAccount: (loggedIn: boolean, matched: boolean) => { cloudState.account = { hydra: loggedIn ? { userId: "hydra-user-A", server: "https://hydra.test" } : null, oneDriveDriveId: matched ? "drive-A" : null, matched }; cloudState.connected = matched; }, connectCloud: () => { cloudState.connected = true; cloudState.login = null; cloudState.pending = 1; }, completeAutomatic: () => { current.operations = []; current.status = { status: "complete" }; current.versions = [version("automatic")]; current.lastOperation = { kind: "automatic", gameId, status: "complete", at }; }, setProgress: (completed: number) => { current.operations[0].completed = completed; } } });
createRoot(document.getElementById("root")!).render(<main className="visual-harness">
  <p className="visual-harness__notice">UJI TAMPILAN · DATA CONTOH · {scenario}</p>
  <h1>Game Contoh</h1>
  <p>Panel halaman game memakai komponen dan stylesheet aplikasi. Bingkai ini khusus pengujian.</p>
  <PersonalCloudBackup gameId={settingsView ? undefined : gameId} />
</main>);
