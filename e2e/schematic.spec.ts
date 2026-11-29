import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject, modeButton } from './helpers';

// Toolbar buttons are icon-only; their titles include the shortcut, e.g. "Select (S)".
const tool = (page: import('@playwright/test').Page, title: RegExp) =>
  page.getByTitle(title);

test.describe('Schematic editor', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
  });

  test('schematic canvas is visible by default', async ({ page }) => {
    const canvas = page.locator('canvas').first();
    await expect(canvas).toBeVisible({ timeout: 10000 });
  });

  test('schematic mode indicator is active', async ({ page }) => {
    await expect(modeButton(page, 'Schematic')).toHaveClass(/bg-copper/);
  });

  test('schematic tools are rendered in toolbar', async ({ page }) => {
    await expect(tool(page, /^Select \(/)).toBeVisible();
    await expect(tool(page, /^Wire \(/)).toBeVisible();
    await expect(tool(page, /^Component \(/)).toBeVisible();
    await expect(tool(page, /^Net Label \(/)).toBeVisible();
    await expect(tool(page, /^Junction \(/)).toBeVisible();
  });

  test('Run ERC button is available', async ({ page }) => {
    await expect(tool(page, /^Run ERC/)).toBeVisible();
  });

  test('annotate button is available', async ({ page }) => {
    await expect(tool(page, /^Annotate/)).toBeVisible();
  });

  test('select tool is active by default', async ({ page }) => {
    await expect(tool(page, /^Select \(/)).toHaveClass(/bg-copper/);
  });

  test('undo and redo buttons are present', async ({ page }) => {
    await expect(tool(page, /^Undo/)).toBeVisible();
    await expect(tool(page, /^Redo/)).toBeVisible();
  });

  test('zoom controls are present', async ({ page }) => {
    await expect(tool(page, /^Zoom In/)).toBeVisible();
    await expect(tool(page, /^Zoom Out/)).toBeVisible();
  });

  test('clicking component tool changes active tool', async ({ page }) => {
    await tool(page, /^Component \(/).click();
    await expect(tool(page, /^Component \(/)).toHaveClass(/bg-copper/);
  });

  test('status bar shows zoom percentage', async ({ page }) => {
    await expect(page.getByText(/^Zoom: \d+%$/)).toBeVisible();
  });
});
