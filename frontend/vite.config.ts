import { readFileSync, readdirSync } from 'node:fs'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import pkg from './package.json' with { type: 'json' }

export default defineConfig({
  plugins: [react(), {
    name: 'pdf-resources',
    generateBundle() {
      // PDF.js resolves these at runtime. Keep CJK fonts and decoders local.
      const pkgDir = 'node_modules/pdfjs-dist/'
      this.emitFile({ type: 'asset', fileName: 'pdf/LICENSE', source: readFileSync(pkgDir + 'LICENSE') })
      for (const dir of ['cmaps', 'standard_fonts', 'iccs', 'wasm']) {
        const root = pkgDir + dir
        for (const file of readdirSync(root)) {
          if (file.startsWith('quickjs')) continue
          this.emitFile({ type: 'asset', fileName: 'pdf/' + dir + '/' + file, source: readFileSync(root + '/' + file) })
        }
      }
    },
  }],
  build: {
    rolldownOptions: {
      output: { codeSplitting: { groups: [{ name: 'pdf-core', test: /pdfjs-dist[\\/]build[\\/]pdf\.mjs$/ }] } },
    },
  },
  define: {
    'import.meta.env.APP_VERSION': JSON.stringify(pkg.version)
  }
})
