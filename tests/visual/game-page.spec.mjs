import { test, expect } from '@playwright/test';
import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const screenshots = fileURLToPath(new URL('../../visual-results/screenshots/', import.meta.url));
const panel = page => page.getByRole('region', { name: 'Personal Cloud Backup' });
async function visit(page, scenario, view = 'game') {
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.goto(`/?scenario=${scenario}&view=${view}`);
  await expect(panel(page).getByRole('button', { name: view === 'settings' ? 'Pulihkan dari perangkat/profil lama' : 'Backup sekarang', exact: true })).toBeVisible();
  await expect(page.getByText('UJI TAMPILAN', { exact: false })).toBeVisible();
  return errors;
}
const cases = ['unconfigured', 'backing-up', 'complete', 'history', 'restoring', 'error'];
for (const scenario of cases) test(`tampilan ${scenario}`, async ({ page }, info) => {
  const errors = await visit(page, scenario);
  const section = panel(page);
  if (scenario === 'unconfigured') {
    await expect(section.getByText('Lokasi save belum dikenali.', { exact: false })).toBeVisible();
    await expect(section.getByRole('button', { name: 'Backup sekarang', exact: true })).toBeDisabled();
    await expect(section.getByRole('button', { name: 'Pulihkan', exact: true })).toBeDisabled();
  } else {
    await expect(section.getByRole('button', { name: 'Buka folder save', exact: true })).toHaveCount(1);
    await expect(section.getByText('slot-1.sav', { exact: false })).toHaveCount(0);
  }
  if (scenario === 'backing-up' || scenario === 'restoring') {
    await expect(section.getByRole('progressbar')).toHaveAttribute('aria-valuenow', scenario === 'restoring' ? '50' : '40');
    await expect(section.getByRole('progressbar')).toBeVisible();
  }
  if (scenario === 'complete') await expect(section.getByText('Backup lokal selesai', { exact: true }).first()).toBeVisible();
  if (scenario === 'history') {
    await section.getByRole('button', { name: 'Pulihkan', exact: true }).click();
    await expect(section.getByRole('button', { name: /^Pulihkan versi/ })).toHaveCount(3);
    await expect(section.getByText('10 file · Backup pengaman')).toBeVisible();
  }
  if (scenario === 'error') await expect(section.getByRole('alert').first()).toBeVisible();
  expect(await section.evaluate(element => element.scrollWidth <= element.clientWidth + 1)).toBe(true);
  const context = await section.locator('.personal-backup__context').boundingBox();
  const card = await section.locator('.personal-backup__card').boundingBox();
  expect(card.y).toBeGreaterThanOrEqual(context.y + context.height);
  expect(Math.abs(card.x - context.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(card.width - context.width)).toBeLessThanOrEqual(1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  const overflow = await section.locator('button').evaluateAll(buttons => buttons.some(button => button.scrollWidth > button.clientWidth + 2));
  expect(overflow).toBe(false);
  expect(errors).toEqual([]);
  await fs.mkdir(screenshots, { recursive: true });
  const file = path.join(screenshots, `${info.project.name}-${scenario}.png`);
  await page.screenshot({ path: file, fullPage: true, animations: 'disabled' });
  await info.attach(scenario, { path: file, contentType: 'image/png' });
});

test('backup dan pemulihan memperbarui panel; pembatalan tidak memulihkan', async ({ page }) => {
  await visit(page, 'history');
  const section = panel(page);
  await section.getByRole('button', { name: 'Backup sekarang', exact: true }).click();
  await expect(section.getByRole('progressbar')).toBeVisible();
  await expect(section.getByText('Backup lokal selesai. Riwayat diperbarui.', { exact: true })).toBeVisible();
  await section.getByRole('button', { name: 'Pulihkan', exact: true }).click();
  page.once('dialog', dialog => dialog.dismiss());
  await section.getByRole('button', { name: /^Pulihkan versi/ }).first().click();
  await expect(section.getByText('Pemulihan dibatalkan.', { exact: true })).toBeVisible();
  page.once('dialog', dialog => dialog.accept());
  await section.getByRole('button', { name: /^Pulihkan versi/ }).first().click();
  await expect(section.getByRole('progressbar')).toBeVisible();
  await expect(section.getByText('Pemulihan selesai.', { exact: true })).toBeVisible();
});
test('tombol folder mengirim ID tersimpan tanpa path dari tampilan', async ({ page }) => {
  await visit(page, 'complete');
  await panel(page).getByRole('button', { name: 'Buka folder save', exact: true }).click();
  const call = await page.evaluate(() => window.visualFixture.calls.find(call => call.action === 'open-save'));
  expect(call).toEqual({ action: 'open-save', gameId: 'custom:visual-fixture', rootId: 'save-one' });
});
test('progres berubah mengikuti status operasi', async ({ page }) => {
  await visit(page, 'backing-up');
  const bar = panel(page).getByRole('progressbar');
  await expect(bar).toHaveAttribute('aria-valuenow', '40');
  await page.evaluate(() => window.visualFixture.setProgress(7));
  await expect(bar).toHaveAttribute('aria-valuenow', '70');
  await expect(panel(page).getByText('7 dari 10 file pada tahap ini')).toBeVisible();
});
test('kegagalan permintaan ditampilkan sebagai alert', async ({ page }) => {
  await visit(page, 'error');
  await panel(page).getByRole('button', { name: 'Backup sekarang', exact: true }).click();
  await expect(panel(page).getByRole('alert').first()).toContainText('Ruang penyimpanan tidak cukup');
  await expect(panel(page).getByRole('button', { name: 'Backup sekarang', exact: true })).toBeEnabled();
});

 test('riwayat dan options tersembunyi; pilihan lokasi tetap dapat diakses', async ({ page }) => {
  await visit(page, 'complete');
  const section = panel(page);
  await expect(section.getByRole('button', { name: /^Pulihkan versi/ })).toHaveCount(0);
  await expect(section.getByRole('button', { name: 'Pilih file save', exact: true })).toHaveCount(0);
  await section.getByRole('button', { name: 'Pilihan backup' }).click();
  await expect(section.getByRole('button', { name: 'Pilih file save', exact: true })).toBeVisible();
  await section.getByRole('button', { name: 'Pulihkan', exact: true }).click();
  await expect(section.getByRole('button', { name: /^Pulihkan versi/ })).toHaveCount(1);
  await section.getByRole('button', { name: 'Tutup riwayat' }).click();
  await expect(section.getByRole('button', { name: /^Pulihkan versi/ })).toHaveCount(0);
});

test('hasil backup otomatis langsung menyegarkan jumlah versi', async ({ page }) => {
  await visit(page, 'backing-up');
  await expect(panel(page).getByRole('progressbar')).toBeVisible();
  await page.evaluate(() => window.visualFixture.completeAutomatic());
  await expect(panel(page).getByText('1 versi di perangkat ini', { exact: true })).toBeVisible();
  await expect(panel(page).getByRole('progressbar')).toHaveCount(0);
  await expect(panel(page).getByRole('button', { name: 'Pulihkan', exact: true })).toBeEnabled();
});

test('OneDrive login displays only the user code and can be cancelled', async ({ page }) => {
  await visit(page, 'complete');
  const cloud = page.getByLabel('OneDrive langsung');
  await expect(cloud.getByRole('textbox')).toHaveCount(0);
  await expect(cloud).not.toContainText('11111111-2222-3333-4444-555555555555');
  await cloud.getByRole('button', { name: 'Hubungkan OneDrive' }).click();
  expect(await page.evaluate(() => window.visualFixture.calls.find(call => call.command === 'login'))).toMatchObject({ clientId: '11111111-2222-3333-4444-555555555555' });
  await expect(cloud.getByText('ABCD-EFGH', { exact: true })).toBeVisible();
  await expect(cloud).toContainText('https://www.microsoft.com/link');
  await expect(cloud.getByRole('button', { name: 'Buka login Microsoft' })).toBeVisible();
  await cloud.getByRole('button', { name: 'Batalkan login' }).click();
  await expect(cloud.getByText('Belum terhubung', { exact: true })).toBeVisible();
});

test('OneDrive download enters local history without starting restore', async ({ page }) => {
  await visit(page, 'complete');
  await page.evaluate(() => window.visualFixture.connectCloud());
  const cloud = page.getByLabel('OneDrive langsung');
  await expect(cloud.getByText('Terhubung', { exact: true })).toBeVisible({ timeout: 8000 });
  await cloud.getByRole('button', { name: 'Lihat versi OneDrive' }).click();
  await cloud.getByRole('button', { name: 'Unduh ke riwayat' }).click();
  await expect(cloud.getByText('Save belum diganti.', { exact: false })).toBeVisible();
  const calls = await page.evaluate(() => window.visualFixture.calls);
  expect(calls.some(call => call.command === 'download')).toBe(true);
  expect(calls.some(call => call.action === 'restore')).toBe(false);
});

test('optimisasi lokal menampilkan progres serta hasil konfirmasi dan pembatalan', async ({ page }) => {
  await visit(page, 'history');
  const section = panel(page);
  await section.getByRole('button', { name: 'Pilihan backup' }).click();
  const optimize = section.getByRole('button', { name: 'Optimalkan backup lokal', exact: true });
  page.once('dialog', dialog => dialog.dismiss());
  await optimize.click();
  await expect(section.getByText('Optimisasi lokal dibatalkan.', { exact: true })).toBeVisible();
  page.once('dialog', dialog => dialog.accept());
  await optimize.click();
  await expect(section.getByRole('progressbar')).toBeVisible();
  await expect(section.getByText('1 dari 2 versi pada tahap ini')).toBeVisible();
  await expect(optimize).toBeDisabled();
  await expect(section.getByText('Optimisasi lokal selesai:', { exact: false })).toBeVisible();
  await expect(optimize).toBeEnabled();
});

test('optimisasi cloud memakai perintah terpisah dan menampilkan hasil pembatalan', async ({ page }) => {
  await visit(page, 'complete');
  await page.evaluate(() => window.visualFixture.connectCloud());
  const cloud = page.getByLabel('OneDrive langsung');
  const optimize = cloud.getByRole('button', { name: 'Optimalkan backup cloud', exact: true });
  await expect(optimize).toBeVisible({ timeout: 8000 });
  page.once('dialog', dialog => dialog.dismiss());
  await optimize.click();
  await expect(cloud.getByText('Optimisasi cloud dibatalkan.', { exact: true })).toBeVisible();
  page.once('dialog', dialog => dialog.accept());
  await optimize.click();
  await expect(optimize).toBeDisabled();
  await expect(cloud.getByText('Optimisasi cloud selesai:', { exact: false })).toBeVisible();
  const calls = await page.evaluate(() => window.visualFixture.calls);
  expect(calls.some(call => call.action === 'cloud' && call.command === 'optimize')).toBe(true);
  expect(calls.some(call => call.action === 'restore')).toBe(false);
});

test('pengaturan menampilkan tombol optimisasi lokal dan cloud tanpa overflow', async ({ page }, info) => {
  await page.goto('/?scenario=history&view=settings');
  await expect(panel(page).getByRole('button', { name: 'Optimalkan backup lokal', exact: true })).toBeVisible();
  await page.evaluate(() => window.visualFixture.connectCloud());
  await expect(panel(page).getByRole('button', { name: 'Optimalkan backup cloud', exact: true })).toBeVisible({ timeout: 8000 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  expect(await panel(page).locator('button').evaluateAll(buttons => buttons.some(button => button.scrollWidth > button.clientWidth + 2))).toBe(false);
  const toggle = panel(page).getByRole('checkbox', { name: 'Rapikan riwayat cloud otomatis' });
  const aligned = await toggle.evaluate(input => {
    const label = input.closest('label').getBoundingClientRect();
    const box = input.getBoundingClientRect();
    return box.width < 30 && box.left - label.left < 8;
  });
  expect(aligned).toBe(true);
  await fs.mkdir(screenshots, { recursive: true });
  await page.screenshot({ path: path.join(screenshots, `${info.project.name}-optimization-settings.png`), fullPage: true, animations: 'disabled' });
});

test('retensi cloud otomatis mengikuti konfirmasi dan dapat dimatikan', async ({ page }) => {
  await visit(page, 'complete');
  await page.evaluate(() => window.visualFixture.connectCloud());
  const checkbox = panel(page).getByRole('checkbox', { name: 'Rapikan riwayat cloud otomatis' });
  await expect(checkbox).toBeVisible({ timeout: 8000 });
  await expect(checkbox).not.toBeChecked();
  page.once('dialog', dialog => dialog.dismiss());
  await checkbox.click();
  await expect(checkbox).not.toBeChecked();
  page.once('dialog', dialog => dialog.accept());
  await checkbox.click();
  await expect(checkbox).toBeChecked();
  await checkbox.click();
  await expect(checkbox).not.toBeChecked();
});

test('pemulihan profil lama meminta semua tujuan, mendukung batal, dan menyegarkan riwayat', async ({ page }, info) => {
  const errors = await visit(page, 'unconfigured');
  const section = panel(page);
  await section.getByRole('button', { name: 'Pulihkan dari perangkat/profil lama', exact: true }).click();
  await section.getByRole('button', { name: 'Cari backup di folder lama' }).click();
  await expect(section.getByText('Game Contoh · Profil sebelum install ulang', { exact: true })).toBeVisible();
  await section.getByRole('button', { name: 'Pilih backup lama' }).click();
  await expect(section.getByText(/buat save, lalu tutup game/)).toBeVisible();
  const restore = section.getByRole('button', { name: 'Pulihkan versi ini', exact: true });
  await expect(restore).toBeDisabled();
  await section.getByRole('button', { name: 'Pilih tujuan lokasi 1', exact: true }).click();
  await expect(restore).toBeDisabled();
  await section.getByRole('button', { name: 'Pilih tujuan lokasi 2', exact: true }).click();
  await expect(restore).toBeEnabled();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await fs.mkdir(screenshots, { recursive: true });
  const file = path.join(screenshots, `${info.project.name}-old-profile.png`);
  await page.screenshot({ path: file, fullPage: true, animations: 'disabled' });
  await info.attach('old-profile', { path: file, contentType: 'image/png' });
  page.once('dialog', dialog => dialog.dismiss());
  await restore.click();
  await expect(restore).toBeVisible();
  page.once('dialog', dialog => dialog.accept());
  await restore.click();
  await expect(section.getByText('Save dari profil lama berhasil dipulihkan. Backup sumber tetap tersimpan.', { exact: true })).toBeVisible();
  await section.getByRole('button', { name: 'Pulihkan', exact: true }).click();
  await expect(section.getByRole('button', { name: /^Pulihkan versi/ })).toHaveCount(2);
  expect(errors).toEqual([]);
});

test('pemulihan profil lama tetap terlihat dan bisa dibatalkan saat menunggu game ditutup', async ({ page }) => {
  const errors = await visit(page, 'unconfigured');
  const section = panel(page);
  const disclosure = section.getByRole('button', { name: 'Pulihkan dari perangkat/profil lama', exact: true });
  await disclosure.click();
  await section.getByRole('button', { name: 'Cari backup di folder lama' }).click();
  await section.getByRole('button', { name: 'Pilih backup lama' }).click();
  page.once('dialog', dialog => dialog.accept());
  await section.getByRole('button', { name: 'Pulihkan setelah game ditutup' }).click();
  await expect(section.getByRole('status').filter({ hasText: 'Buka game, buat save jika belum ada, lalu tutup game.' })).toBeVisible();
  await disclosure.click();
  await section.getByRole('button', { name: 'Batalkan pemulihan' }).click();
  await expect(section.getByText('Pemulihan dibatalkan.', { exact: true })).toBeVisible();
  await expect(section.getByRole('button', { name: 'Batalkan pemulihan' })).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('pemulihan profil lama meminta pemetaan tanpa menunggu game jika folder save sudah ditemukan', async ({ page }) => {
  await visit(page, 'history');
  const section = panel(page);
  await section.getByRole('button', { name: 'Pulihkan dari perangkat/profil lama', exact: true }).click();
  await section.getByRole('button', { name: 'Cari backup di folder lama' }).click();
  await section.getByRole('button', { name: 'Pilih backup lama' }).click();
  await expect(section.getByText(/Folder save sudah ditemukan/)).toBeVisible();
  await expect(section.getByRole('button', { name: 'Pilih tujuan lokasi 1' })).toBeVisible();
  await expect(section.getByRole('button', { name: 'Pulihkan setelah game ditutup' })).toHaveCount(0);
});

test('pemulihan profil lama memakai satu pilihan folder untuk 79 file dan meringkas daftar lokasi', async ({ page }) => {
  await page.goto('/?scenario=history&bulk-restore');
  const section = panel(page);
  await section.getByRole('button', { name: 'Pulihkan dari perangkat/profil lama', exact: true }).click();
  await section.getByRole('button', { name: 'Cari backup di folder lama' }).click();
  await section.getByRole('button', { name: 'Pilih backup lama' }).click();
  const restore = section.getByRole('button', { name: 'Pulihkan versi ini' });
  await expect(restore).toBeDisabled();
  await expect(section.getByRole('button', { name: 'Pilih tujuan lokasi 1', exact: true })).toBeHidden();
  await section.getByRole('button', { name: 'Pilih folder untuk 79 file' }).click();
  await expect(section.getByRole('button', { name: 'Ubah folder untuk 79 file' })).toBeVisible();
  await expect(restore).toBeEnabled();
  await section.getByText('Lihat 79 lokasi save', { exact: true }).click();
  await expect(section.getByRole('button', { name: 'Ubah tujuan lokasi 79', exact: true })).toBeVisible();
});

test('pemulihan profil lama dapat langsung dikonfirmasi jika tujuan sudah cocok', async ({ page }) => {
  await visit(page, 'complete');
  const section = panel(page);
  await section.getByRole('button', { name: 'Pulihkan dari perangkat/profil lama', exact: true }).click();
  await section.getByRole('button', { name: 'Cari backup di folder lama' }).click();
  await section.getByRole('button', { name: 'Pilih backup lama' }).click();
  await expect(section.getByRole('button', { name: 'Ubah tujuan lokasi 1', exact: true })).toBeVisible();
  const restore = section.getByRole('button', { name: 'Pulihkan versi ini', exact: true });
  await expect(restore).toBeEnabled();
  page.once('dialog', dialog => dialog.accept());
  await restore.click();
  await expect(section.getByText('Save dari profil lama berhasil dipulihkan. Backup sumber tetap tersimpan.')).toBeVisible();
});

test('pemulihan profil lama menampilkan tombol di kanan setiap profil tujuan', async ({ page }) => {
  await page.goto('/?scenario=complete&target-profiles');
  const section = panel(page);
  await section.getByRole('button', { name: 'Pulihkan dari perangkat/profil lama', exact: true }).click();
  await section.getByRole('button', { name: 'Cari backup di folder lama' }).click();
  await section.getByRole('button', { name: 'Pilih backup lama' }).click();
  const group = section.getByRole('group', { name: 'Tujuan pemulihan profil baru' });
  await expect(group.getByRole('button', { name: /^Pulihkan di sini/ })).toHaveCount(2);
  await expect(group.getByRole('button', { name: /Ubah tujuan|Pilih tujuan/ })).toHaveCount(0);
  const second = group.getByRole('button', { name: 'Pulihkan di sini, profil 300' });
  const title = group.getByText('Profil 300', { exact: true });
  expect((await second.boundingBox()).x).toBeGreaterThan((await title.boundingBox()).x);
  page.once('dialog', dialog => dialog.accept());
  await second.click();
  await expect(section.getByText('Save dari profil lama berhasil dipulihkan. Backup sumber tetap tersimpan.')).toBeVisible();
  const calls = await page.evaluate(() => window.visualFixture.calls);
  expect(calls).toContainEqual(expect.objectContaining({ command: 'restore', targetProfile: 'target-300' }));
});

test('akun Hydra dan OneDrive ditampilkan sebagai pasangan, login diperlukan dan backup lama ditandai', async ({ page }) => {
  const errors = await visit(page, 'complete');
  const cloud = page.getByLabel('OneDrive langsung');
  await page.evaluate(() => window.visualFixture.setAccount(false, false));
  await expect(cloud.getByText('Profil Hydra: Belum login', { exact: true })).toBeVisible({ timeout: 8000 });
  await expect(cloud.getByRole('button', { name: 'Hubungkan OneDrive', exact: true })).toBeDisabled();
  await page.evaluate(() => window.visualFixture.setAccount(true, true));
  await expect(cloud.getByText('Akun OneDrive: drive-A', { exact: true })).toBeVisible({ timeout: 8000 });
  await expect(cloud.getByText('Pasangan akun Hydra dan OneDrive cocok.', { exact: false })).toBeVisible();
  await panel(page).getByRole('button', { name: 'Pulihkan dari perangkat/profil lama', exact: true }).click();
  await panel(page).getByRole('button', { name: 'Cari backup akun ini di OneDrive', exact: true }).click();
  await expect(panel(page).getByText('Akun cocok', { exact: true })).toBeVisible();
  expect(errors).toEqual([]);
});

test('Settings menampilkan profil dahulu dan membatasi pemulihan ke game yang cocok', async ({ page }) => {
  const errors = await visit(page, 'complete', 'settings');
  const recovery = page.getByLabel('Pemulihan profil lama');
  await recovery.getByRole('button', { name: 'Pulihkan dari perangkat/profil lama' }).click();
  await recovery.getByRole('button', { name: 'Cari backup di folder lama' }).click();
  await expect(recovery.getByText('PC lama', { exact: true })).toBeVisible();
  await expect(recovery.getByText('Game lama lain')).toHaveCount(0);
  await expect(recovery.getByRole('button', { name: 'Pilih backup lama' })).toHaveCount(0);
  await recovery.getByRole('button', { name: 'Lihat detail profil' }).click();
  const details = recovery.getByRole('region', { name: 'Detail profil lama' });
  await expect(details.getByRole('heading', { name: 'Game lama lain' })).toBeVisible();
  await expect(details.getByText('Game dengan ID ini belum tersedia di pustaka saat ini.')).toBeVisible();
  await expect(details.getByRole('button', { name: 'Pilih backup lama' })).toHaveCount(1);
  await details.getByRole('button', { name: 'Pilih backup lama' }).click();
  await expect(recovery.getByRole('group', { name: 'Tujuan pemulihan profil baru' })).toBeVisible();
  await details.getByRole('button', { name: 'Kembali ke daftar profil' }).click();
  await expect(details).toHaveCount(0);
  await expect(recovery.getByRole('group', { name: 'Tujuan pemulihan profil baru' })).toHaveCount(0);
  expect(errors).toEqual([]);
});
