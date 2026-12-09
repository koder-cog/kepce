import { defineConfig } from 'vite';
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import fs from 'fs';
import path from 'path';

function kepceIconChecker() {
  return {
    name: 'kepce-icon-checker',
    enforce: 'pre',
    buildStart() {
      const iconsPath = path.resolve('src/lib/components/ui/icons.js');
      if (fs.existsSync(iconsPath)) {
        const content = fs.readFileSync(iconsPath, 'utf-8');
        const inlineSvgRegex = /([a-zA-Z0-9_-]+)\s*:\s*['"`]<svg/g;
        let match;
        while ((match = inlineSvgRegex.exec(content)) !== null) {
          console.warn(`\n[Kepçe Uyarı] Gömülü (inline) SVG bulundu: "${match[1]}". Lütfen bu ikonu gerçek bir .svg dosyasına ayırın!`);
        }
      }
    }
  };
}

export default defineConfig({
  plugins: [
    kepceIconChecker(),
    sveltekit({
      adapter: adapter({
        // `node build/index.js` ile çalışır; PORT ve HOST env değişkenleriyle kontrol edilir.
        // SSR: her istekte taze HTML - prerender/prefetch/rebuild altyapısı yoktur.
        precompress: true
      }),
      appDir: 'internal',
      inlineStyleThreshold: Infinity,
      paths: {
        relative: false
      },
      csp: {
        mode: 'auto',
        directives: {
          'default-src': ['self'],
          'base-uri': ['self'],
          'object-src': ['none'],
          'font-src': ['self', 'data:'],
          'img-src': ['self', 'data:', 'blob:', 'https:'],
          'script-src': [
            'self',
            'strict-dynamic',
            'https://static.cloudflareinsights.com',
            'https://analitik.kepce.org'
          ],
          'style-src': ['self', 'unsafe-inline'],
          'connect-src': [
            'self',
            'ws:',
            'wss:',
            'https://cloudflareinsights.com',
            'https://analitik.kepce.org'
          ],
          'frame-ancestors': ['none']
        }
      },
      compilerOptions: {
        css: 'external'
      }
    })
  ],

  server: {
    port: 5173,
    proxy: {
      '/api/v1': {
        target: 'http://localhost:8000',
        changeOrigin: true,
      },
      '/static': {
        target: 'http://localhost:8000',
        changeOrigin: true,
      },
    },
  },
  
  preview: {
    port: 4173,
    proxy: {
      '/api/v1': {
        target: 'http://localhost:8000',
        changeOrigin: true,
      },
      '/static': {
        target: 'http://localhost:8000',
        changeOrigin: true,
      },
    },
  },
});
