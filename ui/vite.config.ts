import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({ plugins: [react()], base: './', build: { target: 'safari15', outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 900 } })
