import { defineConfig, globalIgnores } from 'eslint/config';
import coreWebVitals from 'eslint-config-next/core-web-vitals';
import typescript from 'eslint-config-next/typescript';

export default defineConfig([
  globalIgnores([
    '.next/**',
    'next-env.d.ts',
    'public/**',
    'playwright-report/**',
    'test-results/**',
  ]),
  ...coreWebVitals,
  ...typescript,
  {
    rules: {
      '@typescript-eslint/no-explicit-any': 'error',
      '@typescript-eslint/no-unused-vars': [
        'error',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_' },
      ],
      // Also checks the dependency lists of our own hooks, see lib/hooks.ts.
      'react-hooks/exhaustive-deps': [
        'error',
        { additionalHooks: '(useAsyncTask|useCatchCallback)' },
      ],
    },
  },
]);
