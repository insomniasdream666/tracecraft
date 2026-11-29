import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject } from './helpers';

const fileMenu = (page: import('@playwright/test').Page) =>
  page.getByRole('button', { name: 'File', exact: true });

test.describe('File I/O', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
  });

  test('File menu opens on click', async ({ page }) => {
    await fileMenu(page).click();
    await expect(page.getByText('New Project', { exact: true })).toBeVisible();
    await expect(page.getByText('Open Project', { exact: true })).toBeVisible();
  });

  test('File menu shows all expected items', async ({ page }) => {
    await fileMenu(page).click();

    await expect(page.getByText('New Project', { exact: true })).toBeVisible();
    await expect(page.getByText('Open Project', { exact: true })).toBeVisible();
    await expect(page.getByText('Save Project', { exact: true })).toBeVisible();
    await expect(page.getByText('Close Project', { exact: true })).toBeVisible();
    await expect(page.getByText('Export Gerber', { exact: true })).toBeVisible();
    await expect(page.getByText('Export BOM CSV', { exact: true })).toBeVisible();
  });

  test('import options are listed', async ({ page }) => {
    await fileMenu(page).click();

    await expect(page.getByText('Import KiCad Schematic', { exact: true })).toBeVisible();
    await expect(page.getByText('Import KiCad PCB', { exact: true })).toBeVisible();
    await expect(page.locator('span.flex-1', { hasText: /^Import Library$/ })).toBeVisible();
  });

  test('export options are listed', async ({ page }) => {
    await fileMenu(page).click();

    await expect(page.getByText('Export Image (Schematic)', { exact: true })).toBeVisible();
    await expect(page.getByText('Export KiCad Schematic', { exact: true })).toBeVisible();
    await expect(page.getByText('Export KiCad PCB', { exact: true })).toBeVisible();
    await expect(page.getByText('Export Gerber', { exact: true })).toBeVisible();
    await expect(page.getByText('Export Pick-and-Place (CPL)', { exact: true })).toBeVisible();
    await expect(page.getByText('Export SPICE Netlist', { exact: true })).toBeVisible();
    await expect(page.getByText('Export BOM CSV', { exact: true })).toBeVisible();
  });

  test('Save and Close Project are enabled when a project is open', async ({ page }) => {
    await fileMenu(page).click();
    await expect(page.getByRole('button', { name: /Save Project/ })).toBeEnabled();
    await expect(page.getByRole('button', { name: /Close Project/ })).toBeEnabled();
  });

  test('File menu closes on outside click', async ({ page }) => {
    await fileMenu(page).click();
    await expect(page.getByText('New Project', { exact: true })).toBeVisible();

    await page.getByText(/^Zoom: \d+%$/).click();
    await expect(page.getByText('New Project', { exact: true })).not.toBeVisible();
  });
});

test.describe('File I/O without a project', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
  });

  test('Save and Close Project are disabled when no project open', async ({ page }) => {
    await fileMenu(page).click();
    await expect(page.getByRole('button', { name: /Save Project/ })).toBeDisabled();
    await expect(page.getByRole('button', { name: /Close Project/ })).toBeDisabled();
  });
});
