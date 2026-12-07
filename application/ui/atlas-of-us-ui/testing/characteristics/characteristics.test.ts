// The Characteristics tests. Every persona with `characteristics` plays as its own test, all at once. Each one has its
// answers taken back first, so every run starts from nothing, logs in through the ui's login form, and answers every
// characteristic it has on the Characteristics page the way a player would, compares its answers with everyone's, then
// checks the Explore view shows its answers. A test passes when every characteristic it names exists with the choice it
// picks, and the api has saved each answer and nothing else.
import { expect, test, type Page } from '@playwright/test';
import { call, login } from '../harness.ts';
import { personas } from '../personas/index.ts';

const STEP_MS = 30_000;

interface Characteristic {
  id: string;
  name: string;
  choices: string[];
  value: string | null;
}

const answers = (token: string) => call<{ characteristics: Characteristic[] }>('GET', '/profile/characteristics', undefined, token).then((r) => r.characteristics);

//picks a choice, and waits for the api to take it
async function pick(page: Page, name: string, choice: string) {
  const [saved] = await Promise.all([
    page.waitForResponse((r) => /\/api\/profile\/characteristics$/.test(r.url()) && r.request().method() === 'PUT', { timeout: STEP_MS }),
    page.getByRole('group', { name, exact: true }).getByRole('button', { name: choice, exact: true }).click(),
  ]);
  if (!saved.ok()) throw new Error(`saving ${name}: ${saved.status()} ${await saved.text()}`);
}

for (const [file, persona] of Object.entries(personas)) {
  const mine = persona.characteristics;
  if (!mine) continue;

  test(file, async ({ page }) => {
    const token = await login(persona); //makes sure the account exists. The browser logs in through the form
    await call('DELETE', '/profile/characteristics', undefined, token);
    const known = await answers(token);

    await test.step('check its answers', () => {
      const problems = Object.entries(mine).flatMap(([name, choice]) => {
        const c = known.find((x) => x.name === name);
        return !c ? [`no characteristic ${name}`] : !c.choices.includes(choice) ? [`${name} has no choice ${choice}`] : [];
      });
      expect(problems).toEqual([]);
    });

    await test.step('log in', async () => {
      await page.goto('/login?next=/characteristics');
      await page.locator('input[type="tel"]').fill(persona.account.phone);
      await page.locator('input[type="password"]').fill(persona.account.password);
      await page.getByRole('button', { name: 'Log in ▶' }).click();
      await page.waitForURL('**/characteristics');
    });

    await test.step('answer', async () => {
      await expect(page.getByText(`0 of ${known.length} answered`)).toBeVisible({ timeout: STEP_MS });
      for (const [name, choice] of Object.entries(mine)) await test.step(name, () => pick(page, name, choice));
      await expect(page.getByText(`${Object.keys(mine).length} of ${known.length} answered`)).toBeVisible();
    });

    await test.step('saved', async () => {
      const saved = Object.fromEntries((await answers(token)).filter((c) => c.value).map((c) => [c.name, c.value]));
      expect(saved).toEqual(mine);
    });

    await test.step('compare with everyone', async () => {
      await page.getByRole('button', { name: 'Compare with everyone' }).click();
      for (const [name, choice] of Object.entries(mine))
        await expect(page.getByRole('list', { name: `How everyone answered ${name.toLowerCase()}` }).getByText(`${choice} · you`, { exact: true })).toBeVisible();
    });

    await test.step('explore', async () => {
      await page.getByRole('button', { name: 'Explore', exact: true }).click();
      await page.waitForURL('**/characteristics?view=explore');
      for (const [name, choice] of Object.entries(mine))
        await expect(page.getByRole('list', { name: `The choices for ${name.toLowerCase()}` }).getByText(`${choice} · you`, { exact: true })).toBeVisible();
    });
  });
}
