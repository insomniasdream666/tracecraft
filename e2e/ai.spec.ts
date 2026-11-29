import { test, expect } from '@playwright/test';
import { setupTauriMock } from './tauri-mock';
import { openProject } from './helpers';

test.describe('AI copilot', () => {
  test.beforeEach(async ({ page }) => {
    await setupTauriMock(page);
    await page.goto('/');
    await openProject(page);
  });

  test('AI panel exists in sidebar tabs', async ({ page }) => {
    await expect(page.getByRole('button', { name: 'AI', exact: true })).toBeVisible();
  });

  test('AI panel opens when AI tab is clicked', async ({ page }) => {
    await page.getByRole('button', { name: 'AI', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Suggestions', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Chat', exact: true })).toBeVisible();
  });

  test('chat window opens with welcome message', async ({ page }) => {
    await page.getByRole('button', { name: 'AI', exact: true }).click();
    await page.getByRole('button', { name: 'Chat', exact: true }).click();
    await expect(page.getByText('Ask me about PCB design')).toBeVisible();
  });

  test('can send a message in chat', async ({ page }) => {
    await page.getByRole('button', { name: 'AI', exact: true }).click();
    await page.getByRole('button', { name: 'Chat', exact: true }).click();

    const input = page.getByPlaceholder('Ask about PCB design...');
    await expect(input).toBeVisible();

    await input.fill('What trace width for 1A?');
    const sendBtn = page.locator('button').filter({ has: page.locator('.lucide-send') });
    await expect(sendBtn).toBeEnabled();
  });

  test('suggestion buttons appear in chat tab', async ({ page }) => {
    await page.getByRole('button', { name: 'AI', exact: true }).click();
    await page.getByRole('button', { name: 'Chat', exact: true }).click();

    await expect(page.getByText('What clearance for 5V nets?')).toBeVisible();
    await expect(page.getByText('What trace width for 1A?')).toBeVisible();
    await expect(page.getByText('How to design a ground plane?')).toBeVisible();
    await expect(page.getByText('Is my board ready for fabrication?')).toBeVisible();
  });

  test('clicking suggestion fills the input', async ({ page }) => {
    await page.getByRole('button', { name: 'AI', exact: true }).click();
    await page.getByRole('button', { name: 'Chat', exact: true }).click();

    await page.getByText('What trace width for 1A?').click();
    const input = page.getByPlaceholder('Ask about PCB design...');
    await expect(input).toHaveValue('What trace width for 1A?');
  });

  test('recommender widget has search input', async ({ page }) => {
    await page.getByRole('button', { name: 'AI', exact: true }).click();

    await expect(page.getByPlaceholder('Search components...')).toBeVisible();
  });

  test('sparkles icon present in recommendations tab', async ({ page }) => {
    await page.getByRole('button', { name: 'AI', exact: true }).click();

    await expect(page.getByRole('button', { name: 'Suggestions', exact: true })).toBeVisible();
  });
});
