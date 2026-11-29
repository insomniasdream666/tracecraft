import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject, modeButton } from './helpers';
import { APP_NAME, APP_VERSION } from '../src/lib/constants';

test.describe('App shell', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
  });

  test('app loads and shows the toolbar', async ({ page }) => {
    await expect(page.getByRole('button', { name: 'File' })).toBeVisible();
    await expect(modeButton(page, 'Schematic')).toBeVisible();
    await expect(modeButton(page, 'PCB')).toBeVisible();
    await expect(modeButton(page, '3D')).toBeVisible();
  });

  test('app shell renders sidebar and status bar', async ({ page }) => {
    await expect(page.getByRole('button', { name: 'Library', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Layers', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'AI', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Properties', exact: true })).toBeVisible();
  });

  test('window title is TraceCraft', async ({ page }) => {
    await expect(page).toHaveTitle(APP_NAME);
  });

  test('status bar displays app name and version', async ({ page }) => {
    await expect(page.getByText(`${APP_NAME} v${APP_VERSION}`)).toBeVisible();
  });

  test('status bar shows current mode label', async ({ page }) => {
    await expect(page.locator('div.text-xs', { hasText: 'Schematic' }).last()).toBeVisible();
  });

  test('sidebar toggle collapses and expands sidebar', async ({ page }) => {
    const collapse = page.getByTitle('Close sidebar');
    await expect(collapse).toBeVisible();
    await collapse.click();

    await expect(page.getByTitle('Open sidebar')).toBeVisible();
    await page.getByTitle('Open sidebar').click();
    await expect(page.getByTitle('Close sidebar')).toBeVisible();
  });

  test('canvas area is present', async ({ page }) => {
    const canvas = page.locator('canvas').first();
    await expect(canvas).toBeVisible({ timeout: 10000 });
  });
});
