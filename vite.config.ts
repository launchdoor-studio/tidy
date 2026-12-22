import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: { port: 5183, strictPort: true, watch: { ignored: ['**/src-tauri/**', '**/target/**', '**/crates/**', '**/website/**'] } },
  build: { target: 'safari15', chunkSizeWarningLimit: 900 },
})
