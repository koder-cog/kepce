import { describe, it, expect } from 'vitest';
import { GET as getApiRoot } from '../../../routes/(public)/api.md.txt/+server.js';

describe('Markdown doküman uç noktaları', () => {
  it('/api.md.txt kök dokümanını Markdown metin olarak döner', async () => {
    const res = getApiRoot();
    expect(res.status).toBe(200);
    expect(res.headers.get('Content-Type')).toContain('text/plain');
    const text = await res.text();
    expect(text).toContain('# Kepçe API');
    expect(text).toContain('https://kepce.org/api/v1');
    expect(text).toContain('| --- |');
    expect(text).toContain('/api/v1/menus/days');
    expect(text).toContain('/api/v1/public/pricing/istanbul');
    expect(text).toContain('/api/v1/statistics/top-dishes');
    expect(text).toContain('/api/v1/system/status');
    expect(text).not.toContain('/api/v1/menus/dates');
    expect(text).not.toContain('/api/v1/pricing/current');
    expect(text).not.toContain('/api/v1/statistics/overview');
    expect(text).not.toContain('GET /api/v1/status');
  });
});
