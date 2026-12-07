import adapter from '@sveltejs/adapter-static';
import tailwindcss from '@tailwindcss/vite';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		tailwindcss(),
		sveltekit({
			adapter: adapter({
				fallback: 'index.html'
			}),
			paths: {
				base: '',
				relative: false
			},
			alias: {
				'$lib': 'src/lib'
			}
		})
	],
	server: {
		proxy: {
			'/api': 'http://127.0.0.1:8080',
			'/ws': {
				target: 'ws://127.0.0.1:8080',
				ws: true
			}
		}
	}
});
