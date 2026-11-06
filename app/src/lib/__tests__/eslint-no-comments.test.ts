import { ESLint } from 'eslint'
import { describe, expect, it } from 'vitest'

const eslint = new ESLint()

async function noCommentErrors(code: string, filePath: string): Promise<number[]> {
  const [result] = await eslint.lintText(code, { filePath })
  return result.messages.filter((m) => m.ruleId === 'local/no-comments').map((m) => m.line)
}

const TS_SAMPLE = 'src/lib/api/cover-url.ts'
const SVELTE_SAMPLE = 'src/lib/components/CoverImage.svelte'

describe('local/no-comments ESLint rule', () => {
  it('reports line and block comments in TypeScript', async () => {
    const code = 'export const a = 1 // trailing\n/* block */\nexport const b = 2\n/** doc */\nexport const c = 3\n'
    expect(await noCommentErrors(code, TS_SAMPLE)).toEqual([1, 2, 4])
  }, 60_000)

  it('reports HTML comments and script comments in Svelte components', async () => {
    const code = '<script lang="ts">\n  // in script\n  let n = $state(0)\n</script>\n\n<!-- in markup -->\n<p>{n}</p>\n'
    const lines = await noCommentErrors(code, SVELTE_SAMPLE)
    expect(lines).toContain(2)
    expect(lines).toContain(6)
  }, 60_000)

  it('accepts comment markers inside strings and URLs', async () => {
    const ts = "export const url = 'http://cover.localhost/x'\nexport const marker = '/* not a comment */'\n"
    expect(await noCommentErrors(ts, TS_SAMPLE)).toEqual([])
    const svelte = '<script lang="ts">\n  let href = $state(\'https://example.org//path\')\n</script>\n\n<a {href}>x</a>\n'
    expect(await noCommentErrors(svelte, SVELTE_SAMPLE)).toEqual([])
  }, 60_000)
})
