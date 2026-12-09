import { describe, it, expect } from 'vitest';
import { GET as getApiRoot } from '../../../routes/(public)/api.md.txt/+server.js';

describe('Markdown doküman uç noktaları', () => {
  it('/api.md.txt kök dokümanını Markdown metin olarak döner', async () => {
    const res = getApiRoot();
    expect(res.status).toBe(200);
    expect(res.headers.get('Content-Type')).toContain('text/plain');
    const text = await res.text();
    expect(text).toContain('# Kepçe Açık API');
    expect(text).toContain('https://kepce.org/api/v1');
    expect(text).toContain('| --- |');
  });
});
