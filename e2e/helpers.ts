import { Page, expect } from '@playwright/test';

/**
 * Opens a new project through the welcome screen so the editor shell
 * (toolbar, sidebar, status bar) is rendered.
 */
export async function openProject(page: Page, name = 'Test Project') {
  await page.getByRole('button', { name: 'New Project' }).click();
  await page.getByPlaceholder('Project name...').fill(name);
  await page.getByRole('button', { name: 'Create' }).click();
  await expect(page.getByTitle('Schematic', { exact: true })).toBeVisible();
}

/** Toolbar mode button; the toolbar is icon-only and each button has a title. */
export function modeButton(page: Page, title: 'Schematic' | 'PCB' | '3D') {
  return page.getByTitle(title, { exact: true });
}
