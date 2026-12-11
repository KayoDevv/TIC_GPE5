/** Vite bundler configuration for the Charon Tauri v2 desktop frontend. */

import { resolve } from 'node:path';
import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vite';

const DEV_SERVER_PORT = 1420;

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    port: DEV_SERVER_PORT,
    strictPort: true,
    fs: {
      allow: [resolve(__dirname, '../..')]
    }
  }
});
