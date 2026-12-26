import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// base './' lets the same build run inside:
//  - Tauri (WebView2) on Windows
//  - the Android WebView shell served from assets/web/
export default defineConfig({
  plugins: [react()],
  base: './',
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: 'es2022' },
});
