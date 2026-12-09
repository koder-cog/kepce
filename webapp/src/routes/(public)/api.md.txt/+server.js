import { htmlToMarkdown } from '#lib/domain/docs/htmlToMarkdown.js';
import svelteContent from '../api/+page.svelte?raw';

const markdown = htmlToMarkdown(svelteContent);

export function GET() {
  return new Response(markdown, {
    headers: {
      'Content-Type': 'text/plain; charset=utf-8',
      'Cache-Control': 'public, max-age=3600'
    }
  });
}
