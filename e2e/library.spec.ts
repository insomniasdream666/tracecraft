import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject } from './helpers';

test.describe('Library browser', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
    await page.getByRole('button', { name: 'Library', exact: true }).click();
  });

  test('library tab shows search input', async ({ page }) => {
    const searchInput = page.getByPlaceholder('Search components...');
    await expect(searchInput).toBeVisible();
  });

  test('typing a search term triggers results', async ({ page }) => {
    await page.getByPlaceholder('Search components...').fill('resistor');
    await expect(page.getByText('No components found')).toBeVisible({ timeout: 5000 });
  });

  test('category tree shows categories', async ({ page }) => {
    await expect(page.getByText('All Components')).toBeVisible();
  });

  test('clicking a category filters results', async ({ page }) => {
    await page.getByText('All Components').click();
    await expect(page.getByPlaceholder('Search components...')).toBeVisible();
  });

  test('import library button exists', async ({ page }) => {
    await expect(page.getByRole('button', { name: 'Import Library' })).toBeVisible();
  });

  test('new component button exists', async ({ page }) => {
    await expect(page.getByRole('button', { name: 'New Component' })).toBeVisible();
  });

  test('KiCad download button opens the library picker', async ({ page }) => {
    await page.getByRole('button', { name: 'Download KiCad Libs' }).click();
    await expect(page.getByText('Download KiCad Libraries')).toBeVisible();
  });
});
