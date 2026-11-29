import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject, modeButton } from './helpers';

test.describe('PCB editor', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
  });

  test('switch to PCB view', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    const pcbCanvas = page.locator('canvas').first();
    await expect(pcbCanvas).toBeVisible({ timeout: 10000 });
  });

  test('PCB canvas renders after switching', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    await expect(page.getByRole('button', { name: 'Run DRC' })).toBeVisible();
  });

  test('PCB tools are available in toolbar', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    await expect(page.getByTitle(/^Route \(/)).toBeVisible();
    await expect(page.getByTitle(/^Zone \(/)).toBeVisible();
    await expect(page.getByTitle('Board Outline')).toBeVisible();
  });

  test('PCB-specific toolbar buttons appear', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    await expect(page.getByTitle('Sync Netlist')).toBeVisible();
    await expect(page.getByTitle('Ratsnest')).toBeVisible();
  });

  test('status bar updates mode to PCB Layout', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    await expect(page.getByText('PCB Layout', { exact: true })).toBeVisible();
  });

  test('empty board shows placeholder text', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    const placeholder = page.getByText('Drag components from the library to place them on the board');
    await expect(placeholder).toBeVisible({ timeout: 5000 });
  });

  test('Run DRC button exists on PCB canvas', async ({ page }) => {
    await modeButton(page, 'PCB').click();
    await expect(page.getByRole('button', { name: 'Run DRC' })).toBeVisible();
  });
});
