import { dirname } from "node:path";
import { stat } from "node:fs/promises";
import { app, dialog, shell } from "electron";
import { registerEvent } from "./register-event";
import { assertTrustedEpicSender } from "./epic/assert-trusted-sender";
import { WindowManager } from "../services/window-manager";
import { getPersonalBackup, restorePersonalBackup, recoverPersonalBackup, getProfileRecovery, getProfileRestoreQueue } from "../services/personal-cloud-backup";

import { getOneDrive, oneDriveCommand } from "../services/personal-cloud-backup/onedrive";

const string = (value: unknown) => {
  if (typeof value !== "string" || !value || value.length > 1000) throw new Error("Permintaan backup tidak valid.");
  return value;
};

registerEvent("personalBackup", async (event, request: unknown) => {
  assertTrustedEpicSender(event);
  if (!request || typeof request !== "object") throw new Error("Permintaan tidak valid.");
  const input = request as Record<string, unknown>;
  const controller = await getPersonalBackup();
  const parent = WindowManager.mainWindow;
  if (!parent) throw new Error("Jendela utama tidak tersedia.");
  const gameId = typeof input.gameId === "string" ? string(input.gameId) : undefined;
  if (input.action === "profile-recovery") {
    if (input.command === "pending" || input.command === "cancel-pending" || input.command === "choose-pending") {
      const queue = getProfileRestoreQueue(controller);
      if (input.command === "cancel-pending") queue.cancel(string(input.jobId), gameId);
      if (input.command === "choose-pending") queue.choose(string(input.jobId), string(input.targetProfile), gameId);
      return queue.snapshot(gameId);
    }
    const recovery = await getProfileRecovery(gameId);
    if (gameId && ["map", "map-folder", "restore", "defer"].includes(String(input.command)) && recovery.snapshot().selection?.gameId !== gameId) throw new Error("Game tujuan berubah. Pilih ulang backup lama.");
    const confirmRestore = async (token: string) => {
      const targets = await recovery.targets(token);
      const selected = recovery.snapshot().selection!;
      const previewLimit = 12;
      const previewPaths = targets.slice(0, previewLimit).map(root => root.path);
      if (targets.length > previewLimit) {
        previewPaths.push(`… ${targets.length - previewLimit} lokasi lainnya.`);
      }
      const confirmation = await dialog.showMessageBox(parent, { type: "warning", title: "Pulihkan dari profil lama?", message: `Pulihkan ${selected.title}, backup ${new Date(selected.createdAt).toLocaleString()} ke ${selected.targetTitle}?`, detail: `${selected.ownership === "legacy" ? "Backup lama belum mencatat pemilik. Dengan melanjutkan, Anda menautkan salinan backup ini ke akun Hydra aktif.\n\n" : "Pemilik backup cocok dengan akun Hydra dan sumber yang aktif.\n\n"}ID game sumber: ${selected.sourceGameId}.\nID game tujuan: ${selected.gameId}.\nPerangkat sumber: ${selected.deviceId}.\nTujuan pada profil baru (${targets.length} lokasi):\n${previewPaths.join("\n")}\n\nPastikan game dan semua tujuan sesuai. Tutup game. Save saat ini dicadangkan. File dengan nama dan lokasi yang sama diganti oleh versi lama. File tambahan dan backup sumber tetap disimpan.`, buttons: ["Batal", selected.ownership === "legacy" ? "Tautkan dan pulihkan" : "Pulihkan"], defaultId: 0, cancelId: 0, noLink: true });
      if (confirmation.response !== 1) return recovery.snapshot();
      getProfileRestoreQueue(controller).enqueue(recovery, token, JSON.stringify(targets));
      return recovery.snapshot();
    };
    switch (input.command) {
      case "snapshot": return recovery.snapshot();
      case "local": {
        const result = await dialog.showOpenDialog(parent, { title: "Pilih folder yang berisi HydraPersonalBackup lama", properties: ["openDirectory"] });
        if (!result.canceled && result.filePaths[0]) return recovery.listLocal(result.filePaths[0]);
        return recovery.snapshot();
      }
      case "onedrive": return recovery.listCloud(await getOneDrive(controller));
      case "details": return recovery.details(string(input.token));
      case "profiles": return recovery.details();
      case "select": {
        const snapshot = await recovery.select(string(input.token));
        const selected = snapshot?.selection;
        return selected?.targetProfiles?.length === 1 ? confirmRestore(selected.token) : snapshot;
      }
      case "map": {
        const token = string(input.token), rootId = string(input.rootId);
        const selected = recovery.snapshot().selection;
        const root = selected?.token === token ? selected.roots.find(r => r.id === rootId) : undefined;
        if (!root) throw new Error("Pilih ulang backup lama.");
        const defaultPath = root.target || app.getPath("home");
        let target: string | undefined;
        if (root.kind === "file") {
          const result = await dialog.showSaveDialog(parent, { title: "Pilih file tujuan di folder save game saat ini", defaultPath });
          if (!result.canceled) target = result.filePath;
        } else {
          const result = await dialog.showOpenDialog(parent, { title: "Pilih folder save game saat ini", defaultPath, properties: ["openDirectory"] });
          if (!result.canceled) target = result.filePaths[0];
        }
        if (target) return recovery.map(token, rootId, target);
        return recovery.snapshot();
      }
      case "map-folder": {
        const token = string(input.token), folderToken = string(input.folderToken);
        const selected = recovery.snapshot().selection;
        const folder = selected?.token === token ? selected.sourceFolders?.find(group => group.token === folderToken) : undefined;
        if (!folder) throw new Error("Pilih ulang folder dari backup lama.");
        const result = await dialog.showOpenDialog(parent, {
          title: `Pilih folder save saat ini untuk ${folder.files} file`,
          defaultPath: folder.targetFolder || app.getPath("documents"),
          properties: ["openDirectory"],
        });
        if (!result.canceled && result.filePaths[0]) return recovery.mapFolder(token, folderToken, result.filePaths[0]);
        return recovery.snapshot();
      }
      case "restore": {
        const token = string(input.token);
        if (input.targetProfile !== undefined) recovery.chooseTargetProfile(token, string(input.targetProfile));
        return confirmRestore(token);
      }
      case "defer": {
        const token = string(input.token);
        const selected = recovery.snapshot().selection;
        if (!selected || selected.token !== token || selected.targetProfiles?.length) throw new Error("Pilih ulang backup lama.");
        const confirmation = await dialog.showMessageBox(parent, { type: "warning", title: "Antrekan pemulihan save?",
          message: `Pulihkan ${selected.targetTitle} saat lokasi save tersedia?`,
          detail: `Backup ${new Date(selected.createdAt).toLocaleString()} akan dipulihkan di latar belakang setelah Hydra menemukan tujuan dan game ditutup. Jika perlu, buka game, buat save pertama, lalu tutup game. Hydra mencadangkan save tujuan sebelum menggantinya. Jika ada beberapa profil, pilih profil tujuan nanti.${selected.ownership === "legacy" ? "\n\nDengan melanjutkan, Anda juga menyetujui penautan salinan backup lama ke akun Hydra aktif." : ""}`,
          buttons: ["Batal", "Antrekan pemulihan"], defaultId: 0, cancelId: 0, noLink: true });
        if (confirmation.response === 1) getProfileRestoreQueue(controller).enqueue(recovery, token);
        return recovery.snapshot();
      }
      default: throw new Error("Perintah pemulihan profil tidak valid.");
    }
  }
  if (input.action === "cloud") {
    const cloud = await getOneDrive(controller);
    if (input.command === "snapshot") return cloud.snapshot(gameId);
    return oneDriveCommand(async () => {
      let notice: string | undefined;
      switch (input.command) {
        case "auto-retention": {
          if (typeof input.enabled !== "boolean") throw new Error("Pengaturan retensi tidak valid.");
          let enabled = input.enabled;
          if (enabled) {
            const confirmation = await dialog.showMessageBox(parent, { type: "warning", title: "Aktifkan retensi cloud otomatis?", message: "Rapikan riwayat OneDrive setelah unggahan baru terverifikasi?", detail: "Batas versi normal mengikuti pengaturan riwayat lokal untuk setiap game pada perangkat ini. Versi lama dan data yang sudah tidak diperlukan dipindahkan ke Recycle Bin OneDrive. Backup pengaman tetap disimpan. Profil perangkat harus unik untuk setiap PC.", buttons: ["Batal", "Aktifkan"], defaultId: 0, cancelId: 0, noLink: true });
            enabled = confirmation.response === 1;
          }
          await cloud.setAutoRetention(enabled);
          notice = enabled ? "Retensi cloud otomatis aktif." : "Retensi cloud otomatis nonaktif.";
          break;
        }
        case "optimize": {
          const plan = await cloud.planOptimization(gameId);
          if (!plan.remove && !plan.unusedObjects) { notice = "Tidak ada versi cloud lama yang dapat dibersihkan. Backup pengaman dan paket yang belum dapat diverifikasi tetap dipertahankan."; break; }
          const confirmation = await dialog.showMessageBox(parent, { type: "warning", title: "Optimalkan backup cloud?", message: `Pindahkan ${plan.remove} versi lama dan ${plan.unusedObjects ?? 0} file yang tidak diperlukan ke Recycle Bin OneDrive?`, detail: `Ukuran data: ${(plan.removableBytes / 1024 ** 2).toFixed(2)} MiB. Pertahankan ${plan.retention} versi normal terbaru per game pada perangkat ini serta semua backup pengaman. ${plan.protectedCount} paket dilindungi atau belum dapat diverifikasi. Pemeriksaan memerlukan unduhan. Kuota tersedia mengikuti pembaruan OneDrive.`, buttons: ["Batal", "Optimalkan cloud"], defaultId: 0, cancelId: 0, noLink: true });
          notice = confirmation.response === 1 ? (await cloud.optimize(plan.token, gameId)).detail : "Optimisasi cloud dibatalkan.";
          break;
        }
        case "login": await cloud.begin(string(input.clientId)); break;
        case "open-login": {
          const login = cloud.snapshot().login;
          if (!login || login.expiresAt <= Date.now()) throw new Error("Kode login Microsoft tidak aktif atau kedaluwarsa. Mulai login kembali.");
          await shell.openExternal(login.url);
          break;
        }
        case "disconnect": await cloud.disconnect(); break;
        case "sync": await cloud.sync(gameId); break;
        case "list": await cloud.list(string(gameId)); break;
        case "download": {
          const confirmation = await dialog.showMessageBox(parent, { type: "question", title: "Unduh versi OneDrive?", message: "Unduh ke riwayat backup lokal?", detail: "Save game belum diganti. Setelah selesai, pilih versi tersebut pada riwayat lokal dan konfirmasikan pemulihan.", buttons: ["Batal", "Unduh"], defaultId: 0, cancelId: 0, noLink: true });
          if (confirmation.response === 1) await cloud.download(string(gameId), string(input.name));
          break;
        }
        default: throw new Error("Perintah OneDrive tidak valid.");
      }
      return { ...cloud.snapshot(gameId), notice };
    });
  }
  switch (input.action) {
    case "optimize": {
      const plan = await controller.planOptimization(gameId);
      if (!plan.compress && !plan.remove) return { ...await controller.snapshot(gameId), notice: "Backup lokal sudah optimal. Tidak ada versi yang perlu diproses." };
      const confirmation = await dialog.showMessageBox(parent, { type: "warning", title: "Optimalkan backup lokal?", message: `Kompresi ${plan.compress} versi dan hapus ${plan.remove} versi lama?`, detail: `Versi lama di luar batas riwayat mencakup ${(plan.removableBytes / 1024 ** 2).toFixed(2)} MiB data. Penghematan kompresi baru diketahui setelah selesai. Pertahankan ${plan.retention} versi normal terbaru per game dan semua backup pengaman. Proses memerlukan ruang sementara; backup asli dipertahankan sampai hasil terverifikasi. Backup terkompresi membutuhkan aplikasi baru ini untuk pemulihan. Save game dan perangkat lain tidak diubah.`, buttons: ["Batal", "Optimalkan lokal"], defaultId: 0, cancelId: 0, noLink: true });
      const notice = confirmation.response === 1 ? (await controller.optimize(plan.token, gameId)).detail : "Optimisasi lokal dibatalkan.";
      return { ...await controller.snapshot(gameId), notice };
    }
    case "open-save":
    case "open-backup": {
      // Resolve only saved configuration; never accept a renderer-supplied path.
      if (input.action === "open-backup") await controller.refreshCatalog();
      const snapshot = await controller.snapshot(gameId, true);
      const root = input.action === "open-save" ? snapshot.roots.find(item => item.id === string(input.rootId)) : undefined;
      if (input.action === "open-save" && !root) throw new Error("Lokasi save belum diatur atau sudah berubah. Deteksi ulang lokasi save.");
      const target = root ? (root.kind === "file" ? dirname(root.path) : root.path) : snapshot.backupDirectory;
      if (!target) throw new Error("Folder backup belum dipilih.");
      const info = await stat(target).catch((error: NodeJS.ErrnoException) => {
        if (error.code === "ENOENT") throw new Error(root ? "Lokasi save sudah tidak ditemukan. Deteksi ulang atau pilih lokasi save." : "Folder backup belum tersedia. Buat backup terlebih dahulu atau periksa folder sinkronisasi.");
        throw error;
      });
      if (info.isDirectory()) {
        const failure = await shell.openPath(target);
        if (failure) throw new Error(`Tidak dapat membuka folder: ${failure}`);
      } else throw new Error("Lokasi bukan file save atau folder yang dapat dibuka.");
      return snapshot;
    }
    case "open-recovery": {
      const recovery = (await controller.snapshot(string(gameId), true)).recovery;
      if (!recovery) throw new Error("Tidak ada catatan pemulihan terputus.");
      shell.showItemInFolder(recovery.journal);
      return controller.snapshot(gameId, true);
    }
    case "recover": {
      const recovery = (await controller.snapshot(string(gameId), true)).recovery;
      if (!recovery?.automatic) throw new Error("Catatan pemulihan memerlukan pemeriksaan manual. Buka folder catatan dan jangan hapus file pengaman.");
      const confirmation = await dialog.showMessageBox(parent, { type: "warning", title: "Tangani pemulihan terputus?", message: recovery.committed ? "Periksa dan selesaikan pemulihan sebelumnya?" : "Kembalikan kondisi sebelum pemulihan yang terputus?", detail: "Tutup game terlebih dahulu. File yang perlu dipindahkan tetap disimpan sebagai file pengaman di samping lokasi save. Jika kondisi tidak dapat dipastikan, operasi dihentikan untuk pemeriksaan manual.", buttons: ["Batal", "Lanjutkan"], defaultId: 0, cancelId: 0, noLink: true });
      if (confirmation.response === 1) await recoverPersonalBackup(string(gameId));
      break;
    }
    case "progress": return controller.progressSnapshot(gameId);
    case "snapshot": return controller.snapshot(gameId, input.lightweight === true);
    case "configure": {
      if (typeof input.enabled !== "boolean" || !Number.isInteger(input.retention)) throw new Error("Pengaturan tidak valid.");
      await controller.configure({ enabled: input.enabled, retention: input.retention as number, setupCompleted: input.setupCompleted as boolean | undefined });
      break;
    }
    case "destination": {
      const result = await dialog.showOpenDialog(parent, { title: "Pilih folder sinkronisasi cloud", properties: ["openDirectory", "createDirectory"] });
      if (!result.canceled && result.filePaths[0]) await controller.configure({ destination: result.filePaths[0] });
      break;
    }
    case "ludusavi": {
      const result = await dialog.showOpenDialog(parent, { title: "Pilih ludusavi.exe", filters: [{ name: "Ludusavi", extensions: ["exe"] }], properties: ["openFile"] });
      if (!result.canceled && result.filePaths[0]) await controller.configure({ ludusavi: result.filePaths[0] });
      break;
    }
    case "manifest": await controller.updateManifest(); break;
    case "detect": await controller.detect(string(gameId)); break;
    case "manual": {
      const properties: Array<"openDirectory" | "openFile" | "multiSelections"> = input.kind === "file" ? ["openFile", "multiSelections"] : ["openDirectory"];
      const result = await dialog.showOpenDialog(parent, { title: "Pilih lokasi save game", properties });
      if (!result.canceled && result.filePaths.length) await controller.manual(string(gameId), result.filePaths.map(file => ({ path: file })));
      break;
    }
    case "backup": await controller.backup(string(gameId)); break;
    case "restore": {
      const versionId = string(input.versionId);
      const snapshot = await controller.snapshot(string(gameId));
      const version = snapshot.versions.find(item => item.id === versionId);
      if (!version) throw new Error("Versi belum lengkap atau tidak tersedia.");
      const filePolicy = version.reason === "profile-recovery"
        ? "File dengan nama dan lokasi yang sama diganti oleh versi lama. File tambahan tetap disimpan."
        : "File tambahan di lokasi save terpilih akan ikut diganti sesuai versi ini.";
      const confirmation = await dialog.showMessageBox(parent, { type: "warning", title: "Pulihkan save game?", message: `Pulihkan backup ${new Date(version.createdAt).toLocaleString()}?`, detail: `Tutup game terlebih dahulu. Kondisi save saat ini akan dicadangkan sebelum diganti. ${filePolicy}`, buttons: ["Batal", "Pulihkan"], defaultId: 0, cancelId: 0, noLink: true });
      if (confirmation.response === 1) await restorePersonalBackup(string(gameId), versionId);
      break;
    }
    default: throw new Error("Operasi tidak dikenal.");
  }
  return controller.snapshot(gameId);
});
