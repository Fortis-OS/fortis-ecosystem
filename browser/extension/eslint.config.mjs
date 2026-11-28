// Catches names that are used but never defined (the popup's "showLock is not defined").
// Run: browser/extension/lint.sh
import globals from "globals";

export default [
  {
    files: ["src/**/*.js"],
    languageOptions: {
      ecmaVersion: 2023,
      sourceType: "script",
      globals: { ...globals.browser, ...globals.webextensions },
    },
    rules: {
      "no-undef": "error",
      "no-unused-vars": ["error", { args: "none", caughtErrors: "none" }],
      "no-redeclare": "error",
      "no-dupe-keys": "error",
      "no-unreachable": "error",
    },
  },
  {
    // Chromium runs it as the MV3 service worker.
    files: ["src/background.js"],
    languageOptions: { globals: { importScripts: "readonly" } },
  },
];
