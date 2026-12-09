import { redirect } from '@sveltejs/kit';

export function load({ params, url }) {
  const id = params?.id;
  const threadId = params?.threadId || url.searchParams.get('thread');
  const target = threadId ? `/menu/${id}/${threadId}` : `/menu/${id}`;
  redirect(301, target);
}
