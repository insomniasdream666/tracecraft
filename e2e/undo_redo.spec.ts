import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject, modeButton } from './helpers';

const undo = (page: import('@playwright/test').Page) => page.getByTitle(/^Undo/);
const redo = (page: import('@playwright/test').Page) => page.getByTitle(/^Redo/);

test.describe('Undo/redo', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
  });

  test('undo and redo buttons are present in toolbar', async ({ page }) => {
    await expect(undo(page)).toBeVisible();
    await expect(redo(page)).toBeVisible();
  });

  test('undo and redo buttons exist in schematic mode', async ({ page }) => {
    await expect(undo(page)).toBeVisible();
    await expect(redo(page)).toBeVisible();
  });

  test('undo and redo buttons exist in PCB mode', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    await expect(undo(page)).toBeVisible();
    await expect(redo(page)).toBeVisible();
  });

  test.fixme('undo and redo buttons exist in 3D preview mode', async ({ page }) => {
    await modeButton(page, '3D').click();
    await expect(undo(page)).toBeVisible();
    await expect(redo(page)).toBeVisible();
  });

  test('undo shortcut tooltip is displayed', async ({ page }) => {
    await expect(page.getByTitle('Undo (Ctrl+Z)')).toBeVisible();
  });

  test('redo shortcut tooltip is displayed', async ({ page }) => {
    await expect(page.getByTitle('Redo (Ctrl+Shift+Z)')).toBeVisible();
  });
});
