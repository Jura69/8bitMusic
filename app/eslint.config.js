import svelte from 'eslint-plugin-svelte'
import tseslint from 'typescript-eslint'
import svelteConfig from './svelte.config.js'

const TAURI_ONLY_API = 'Chỉ src/lib/api được gọi Tauri (@tauri-apps/api, __TAURI_INTERNALS__).'
const TAURI_FLOW = 'Luồng import một chiều: lib/api -> lib/stores -> lib/components.'

export default tseslint.config(
  ...tseslint.configs.recommended,
  ...svelte.configs['flat/recommended'],
  {
    files: ['**/*.svelte', '**/*.svelte.ts', '**/*.svelte.js'],
    languageOptions: {
      parserOptions: {
        projectService: true,
        extraFileExtensions: ['.svelte'],
        parser: tseslint.parser,
        svelteConfig,
      },
    },
  },
  {
    rules: {
      'svelte/no-at-html-tags': 'error',
      '@typescript-eslint/no-unused-vars': [
        'error',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_' },
      ],
    },
  },
  // Inline `eslint-disable` comments cannot switch rules off; unused directives are errors.
  {
    linterOptions: { noInlineConfig: true, reportUnusedDisableDirectives: 'error' },
  },
  // One-way imports: lib/api -> lib/stores -> lib/components. Each directory gets exactly one
  // object declaring no-restricted-imports, because a later object replaces the options of an
  // earlier one for the same rule.
  {
    files: ['src/lib/api/**'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            { group: ['**/stores', '**/stores/**'], message: TAURI_FLOW },
            { group: ['**/components', '**/components/**'], message: TAURI_FLOW },
          ],
        },
      ],
    },
  },
  {
    files: ['src/lib/stores/**'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          paths: [{ name: '@tauri-apps/api', message: TAURI_ONLY_API }],
          patterns: [
            { group: ['@tauri-apps/api/*'], message: TAURI_ONLY_API },
            { group: ['**/components', '**/components/**'], message: TAURI_FLOW },
          ],
        },
      ],
    },
  },
  {
    files: ['src/**'],
    ignores: ['src/lib/api/**', 'src/lib/stores/**'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          paths: [{ name: '@tauri-apps/api', message: TAURI_ONLY_API }],
          patterns: [{ group: ['@tauri-apps/api/*'], message: TAURI_ONLY_API }],
        },
      ],
    },
  },
  {
    files: ['src/**'],
    ignores: ['src/lib/api/**'],
    rules: {
      'no-restricted-syntax': [
        'error',
        { selector: "Identifier[name='__TAURI_INTERNALS__']", message: TAURI_ONLY_API },
        { selector: 'ImportExpression', message: 'Không dùng import() động ngoài src/lib/api.' },
      ],
    },
  },
  {
    ignores: ['dist/**', 'node_modules/**', 'src-tauri/**'],
  },
)
