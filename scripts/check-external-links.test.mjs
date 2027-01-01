import { describe, expect, test } from 'bun:test';
import { checkUrl, classify, collectLinks } from './check-external-links.mjs';

describe('documentation external-link audit', () => {
	test('keeps source locations and extracts HTML, nested badge targets and bare URLs', () => {
		const source =
			'[page](https://example.org/a)\n<a href="https://example.org/b?a=1&amp;b=2">b</a>\n[![badge](https://example.org/badge)](https://example.org/target)\n`https://example.org/bare`.\n';
		const links = collectLinks(source, 'README.md');
		expect(links.map((item) => [item.line, item.url])).toEqual([
			[1, 'https://example.org/a'],
			[2, 'https://example.org/b?a=1&b=2'],
			[3, 'https://example.org/badge'],
			[3, 'https://example.org/target'],
			[4, 'https://example.org/bare'],
		]);
	});

	test('confirms HEAD 404 with repeated GET, preserving redirect and attempt evidence', async () => {
		const methods = [];
		const result = await checkUrl('https://example.org/missing', {
			wait: async () => {},
			fetchImpl: async (_url, options) => {
				methods.push(options.method);
				expect(options.signal).toBeInstanceOf(AbortSignal);
				return new Response('', { status: 404 });
			},
		});
		expect(methods).toEqual(['HEAD', 'GET', 'GET', 'GET']);
		expect(result.outcome).toBe('broken');
		expect(result.attempts).toHaveLength(4);
	});

	test('does not call a one-off 404 a confirmed broken link', async () => {
		const result = await checkUrl('https://example.org/missing', { retries: 0, fetchImpl: async () => new Response('', { status: 404 }) });
		expect(result.outcome).toBe('http-other');
	});

	test('falls back from HEAD rejection, cancels the body, and recognizes a reachable target', async () => {
		let canceled = false;
		const result = await checkUrl('https://example.org/a', {
			fetchImpl: async (_url, options) =>
				options.method === 'HEAD'
					? new Response('', { status: 403 })
					: new Response(
							new ReadableStream({
								cancel() {
									canceled = true;
								},
							}),
							{ status: 200 },
						),
		});
		expect(result.outcome).toBe('reachable');
		expect(canceled).toBe(true);
	});

	test('retries network errors and respects short Retry-After without misclassifying anti-bot responses', async () => {
		const waits = [];
		let count = 0;
		const result = await checkUrl('https://example.org/a', {
			wait: async (ms) => waits.push(ms),
			fetchImpl: async () => {
				if (count++ === 0) throw Object.assign(new Error('timeout'), { code: 'ETIMEDOUT' });
				return new Response('', { status: 429, headers: { 'retry-after': '3' } });
			},
		});
		expect(result.outcome).toBe('blocked');
		expect(waits).toEqual([1000, 3000]);
		expect(result.attempts[0].code).toBe('ETIMEDOUT');
		expect(result.attempts[0].errorKind).toBe('timeout');
		expect(classify({ error: 'timeout' })).toBe('network');
		expect(classify({ status: 503 })).toBe('http-other');
	});

	test('separates request deadlines from DNS and connection failures', async () => {
		const timeout = await checkUrl('https://example.org/a', {
			retries: 0,
			fetchImpl: async () => {
				throw new DOMException('deadline exceeded', 'TimeoutError');
			},
		});
		const network = await checkUrl('https://example.org/a', {
			retries: 0,
			fetchImpl: async () => {
				throw Object.assign(new Error('DNS lookup failed'), { code: 'ENOTFOUND' });
			},
		});
		expect(timeout.outcome).toBe('timeout');
		expect(network.outcome).toBe('network');
	});

	test('leaves a long server backoff for a later run', async () => {
		const result = await checkUrl('https://example.org/a', {
			wait: async () => {
				throw new Error('must not retry before a long Retry-After');
			},
			fetchImpl: async () => new Response('', { status: 429, headers: { 'retry-after': '3600' } }),
		});
		expect(result.outcome).toBe('blocked');
		expect(result.attempts).toHaveLength(1);
	});

	test('does not bypass a long Retry-After when HEAD is blocked', async () => {
		const result = await checkUrl('https://example.org/a', {
			wait: async () => {
				throw new Error('must not retry before a long Retry-After');
			},
			fetchImpl: async () => new Response('', { status: 403, headers: { 'retry-after': '3600' } }),
		});
		expect(result.outcome).toBe('blocked');
		expect(result.attempts.map((attempt) => attempt.method)).toEqual(['HEAD']);
	});
});
