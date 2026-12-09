import {
  negotiateMediaType,
  handleRootNegotiatedResponse,
  formatJson404,
  ERROR_MEDIA_TYPES,
  ROOT_MEDIA_TYPES
} from '$lib/server/agentRepresentation.js';

export async function handle({ event, resolve }) {
  const { pathname, search } = event.url;

  // Kök dizinde yapay zeka ajanları ve araçlar için RFC 9110 içerik pazarlığı
  if (pathname === '/' && event.request.method === 'GET') {
    const preferredType = negotiateMediaType(event.request, ROOT_MEDIA_TYPES);
    if (preferredType !== 'text/html') {
      return await handleRootNegotiatedResponse(preferredType);
    }
  }

  // Standalone Node / Preview ortamında /api/v1 ve /static isteklerini backend API'ye proxy'le
  if (pathname.startsWith('/api/v1/') || pathname.startsWith('/static/')) {
    const apiInternal = process.env.API_INTERNAL || 'http://127.0.0.1:8000';
    const targetUrl = `${apiInternal}${pathname}${search}`;
    try {
      const headers = new Headers(event.request.headers);
      headers.set('host', new URL(apiInternal).host);

      const requestInit = {
        method: event.request.method,
        headers,
        duplex: 'half'
      };

      if (event.request.method !== 'GET' && event.request.method !== 'HEAD') {
        requestInit.body = event.request.body;
      }

      return await fetch(targetUrl, requestInit);
    } catch {
      return new Response(JSON.stringify({ error: 'Backend API bağlantı hatası' }), {
        status: 502,
        headers: { 'Content-Type': 'application/json' }
      });
    }
  }

  const response = await resolve(event);

  // Ajanlar için yapılandırılmış JSON 404 yanıtı (Content Negotiation)
  if (response.status === 404) {
    const errorType = negotiateMediaType(event.request, ERROR_MEDIA_TYPES);
    if (errorType === 'application/json') {
      return formatJson404(pathname);
    }
    if (!response.headers.has('cache-control')) {
      response.headers.set('cache-control', 'public, max-age=300, s-maxage=600');
    }
  }

  return response;
}
