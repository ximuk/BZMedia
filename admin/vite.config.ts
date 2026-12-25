import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';

const target = 'http://127.0.0.1:8080';

export default defineConfig({
  base: '/admin/',
  plugins: [vue()],
  server: {
    port: 5174,
    proxy: {
      '/emby': target,
      '/System': target,
      '/Users': target,
      '/Sessions': target,
      '/Library': target,
      '/Items': target,
      '/Videos': target,
      '/health': target,
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
});