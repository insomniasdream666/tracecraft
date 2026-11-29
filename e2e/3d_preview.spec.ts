import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject, modeButton } from './helpers';

// Known issue: @react-three/drei 9.122 needs @react-three/fiber ^8 and React 18,
// but the app has fiber 9.6.1 and React 19. Opening the 3D view throws on load.
test.describe('3D preview', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
  });

  test('3D tab button exists in toolbar', async ({ page }) => {
    await expect(modeButton(page, '3D')).toBeVisible();
  });

  test.fixme('switch to 3D preview tab', async ({ page }) => {
    await modeButton(page, '3D').click();
    const canvas = page.locator('canvas').first();
    await expect(canvas).toBeVisible({ timeout: 10000 });
  });

  test.fixme('3D viewer renders canvas', async ({ page }) => {
    await modeButton(page, '3D').click();
    const threeCanvas = page.locator('canvas').first();
    await expect(threeCanvas).toBeVisible({ timeout: 10000 });
  });

  test.fixme('layer visibility toggle checkboxes appear', async ({ page }) => {
    await modeButton(page, '3D').click();
    await expect(page.getByText('Copper', { exact: true })).toBeVisible();
    await expect(page.getByText('Silkscreen', { exact: true })).toBeVisible();
  });

  test.fixme('Copper checkbox toggles visibility', async ({ page }) => {
    await modeButton(page, '3D').click();
    const copperCheckbox = page.locator('label').filter({ hasText: 'Copper' }).locator('input[type="checkbox"]');
    await expect(copperCheckbox).toBeVisible();
    await copperCheckbox.click();
    await expect(copperCheckbox).not.toBeChecked();
  });

  test.fixme('Silkscreen checkbox toggles visibility', async ({ page }) => {
    await modeButton(page, '3D').click();
    const silkscreenCheckbox = page.locator('label').filter({ hasText: 'Silkscreen' }).locator('input[type="checkbox"]');
    await expect(silkscreenCheckbox).toBeVisible();
    await silkscreenCheckbox.click();
    await expect(silkscreenCheckbox).not.toBeChecked();
  });

  test.fixme('Measure button appears in 3D view', async ({ page }) => {
    await modeButton(page, '3D').click();
    await expect(page.getByRole('button', { name: 'Measure', exact: true })).toBeVisible();
  });

  test.fixme('status bar updates mode to 3D Preview', async ({ page }) => {
    await modeButton(page, '3D').click();
    await expect(page.getByText('3D Preview', { exact: true })).toBeVisible();
  });
});
