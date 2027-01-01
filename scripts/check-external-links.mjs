#!/usr/bin/env bun
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export function collectLinks(source, file) {
	const mentions = [];
	const ranges = [];
	// Keep the same extraction scope as the original 666-URL documentation inventory.
	const pattern = /!?\[[^\]]*\]\((?<markdown>[^)]+)\)|(?:href|src)=["'](?<html>[^"']+)["']/g;
	for (const match of source.matchAll(pattern)) {
		const url = (match.groups.markdown ?? match.groups.html).replace(/&amp;/g, '&');
		if (/^https?:\/\//.test(url)) mentions.push({ file, line: source.slice(0, match.index).split('\n').length, url });
		ranges.push([match.index, match.index + match[0].length]);
	}
	let bareSource = source;
	for (const [start, end] of ranges.reverse()) {
		bareSource = bareSource.slice(0, start) + bareSource.slice(start, end).replace(/[^\n]/g, ' ') + bareSource.slice(end);
	}
	for (const match of bareSource.matchAll(/https?:\/\/[^\s<>"'\x60]+/g)) {
		const url = match[0].replace(/[)\]}>.,;:，。；、]+$/u, '').replace(/&amp;/g, '&');
		mentions.push({ file, line: source.slice(0, match.index).split('\n').length, url });
	}
	return mentions;
}

export function classify(attempt) {
	if (attempt.error) return attempt.errorKind === 'timeout' ? 'timeout' : 'network';
	if (attempt.status >= 200 && attempt.status < 400) return 'reachable';
	if ([404, 410].includes(attempt.status)) return 'broken';
	if ([403, 429].includes(attempt.status)) return 'blocked';
	return 'http-other';
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function checkUrl(url, options = {}) {
	const { timeoutMs = 10000, retries = 2, fetchImpl = fetch, wait = sleep, reserve = async () => {}, now = () => performance.now() } = options;
	const attempts = [];
	async function request(method) {
		await reserve(url);
		const started = now();
		try {
			const response = await fetchImpl(url, {
				method,
				redirect: 'follow',
				signal: AbortSignal.timeout(timeoutMs),
				headers: { 'user-agent': 'Millennium-documentation-link-audit/1.0', ...(method === 'GET' ? { range: 'bytes=0-1023' } : {}) },
			});
			const retryAfter = response.headers.get('retry-after');
			const seconds = Number(retryAfter);
			const retryAfterMs = retryAfter ? (Number.isFinite(seconds) ? seconds * 1000 : Date.parse(retryAfter) - Date.now()) : 0;
			const attempt = {
				method,
				status: response.status,
				finalUrl: response.url || url,
				elapsedMs: Math.round(now() - started),
				...(retryAfter ? { retryAfter, retryAfterMs: Math.max(0, retryAfterMs || 0) } : {}),
			};
			// Inspect only headers, including on Range GET fallback; never download a resource body.
			try {
				await response.body?.cancel();
			} catch {
				// Headers already provide the HTTP result; cancellation is best effort.
			}
			attempts.push(attempt);
			return attempt;
		} catch (error) {
			const code = error.code ?? error.cause?.code ?? null;
			const errorKind = ['TimeoutError', 'AbortError'].includes(error.name) || /(?:TIMED?OUT|TIMEOUT)/.test(String(code)) ? 'timeout' : 'network';
			const attempt = { method, error: String(error), code, errorKind, elapsedMs: Math.round(now() - started) };
			attempts.push(attempt);
			return attempt;
		}
	}
	let last;
	for (let retry = 0; retry <= retries; retry++) {
		last = await request(retry === 0 ? 'HEAD' : 'GET');
		if (last.retryAfterMs > 30000) break;
		if (last.status === 405 || last.status === 501 || (retry === 0 && [403, 404, 410].includes(last.status))) {
			if (last.retryAfterMs) await wait(last.retryAfterMs);
			last = await request('GET');
		}
		if (classify(last) === 'reachable') break;
		// Do not keep hitting an origin that requests a long backoff. A later run can resume it.
		if (last.retryAfterMs > 30000) break;
		if (retry < retries) await wait(Math.max(1000 * 2 ** retry, last.retryAfterMs || 0));
	}
	const outcome = classify(last);
	// A HEAD-only response is insufficient evidence for removing a URL.
	const confirmed = outcome === 'broken' && attempts.filter((attempt) => attempt.method === 'GET' && [404, 410].includes(attempt.status)).length >= 2;
	return { url, outcome: outcome === 'broken' && !confirmed ? 'http-other' : outcome, attempts };
}

function parseArguments(args) {
	const options = {
		root: path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..'),
		output: '.agent-work/artifacts/external-link-audit/external-links.json',
		concurrency: 4,
		delayMs: 600,
		timeoutMs: 10000,
		retries: 2,
	};
	for (let i = 0; i < args.length; i++) {
		const name = args[i];
		if (name === '--inventory-only') options.inventoryOnly = true;
		else if (name === '--help') options.help = true;
		else if (['--root', '--output', '--input', '--resume', '--limit', '--concurrency', '--delay-ms', '--timeout-ms', '--retries'].includes(name)) {
			const value = args[++i];
			if (value === undefined || value.startsWith('--')) throw new Error(`Missing value for ${name}`);
			const key = name.slice(2).replace(/-([a-z])/g, (_, letter) => letter.toUpperCase());
			options[key] = ['limit', 'concurrency', 'delayMs', 'timeoutMs', 'retries'].includes(key) ? Number(value) : value;
		} else throw new Error(`Unknown argument: ${name}`);
	}
	for (const [key, min, max] of [
		['concurrency', 1, 8],
		['delayMs', 100, 60000],
		['timeoutMs', 100, 60000],
		['retries', 0, 5],
		['limit', 1, 10000],
	]) {
		if (options[key] !== undefined && (!Number.isInteger(options[key]) || options[key] < min || options[key] > max)) throw new Error(`Invalid ${key}: ${options[key]}`);
	}
	options.root = path.resolve(options.root);
	options.output = path.resolve(options.root, options.output);
	return options;
}

export async function main(args) {
	const options = parseArguments(args);
	if (options.help) {
		console.log(
			'bun scripts/check-external-links.mjs [--inventory-only] [--output path] [--input inventory.json] [--resume results.json] [--limit n] [--concurrency 4] [--delay-ms 600] [--timeout-ms 10000] [--retries 2]',
		);
		return;
	}
	let inventory;
	if (options.input) inventory = JSON.parse(fs.readFileSync(path.resolve(options.root, options.input), 'utf8')).inventory;
	else {
		const files = execFileSync('git', ['ls-files', '-z', '*.md'], { cwd: options.root, encoding: 'utf8' }).split('\0').filter(Boolean);
		const links = new Map();
		for (const file of files) {
			for (const { url, ...reference } of collectLinks(fs.readFileSync(path.join(options.root, file), 'utf8'), file)) {
				if (!links.has(url)) links.set(url, []);
				links.get(url).push(reference);
			}
		}
		inventory = {
			gitHead: execFileSync('git', ['rev-parse', 'HEAD'], { cwd: options.root, encoding: 'utf8' }).trim(),
			files: files.length,
			occurrences: [...links.values()].reduce((total, references) => total + references.length, 0),
			links: [...links].sort(([a], [b]) => a.localeCompare(b, 'en')).map(([url, references]) => ({ url, references })),
		};
	}
	if (!Array.isArray(inventory?.links)) throw new Error('Input must contain an inventory.links array');
	const output = {
		startedAt: new Date().toISOString(),
		options: {
			concurrency: options.concurrency,
			perOriginConcurrency: 1,
			proxyEnvironmentConfigured: Boolean(process.env.HTTPS_PROXY || process.env.HTTP_PROXY || process.env.https_proxy || process.env.http_proxy),
			delayMs: options.delayMs,
			timeoutMs: options.timeoutMs,
			retries: options.retries,
		},
		inventory,
		results: [],
	};
	if (options.resume) {
		const previous = JSON.parse(fs.readFileSync(path.resolve(options.root, options.resume), 'utf8'));
		const urls = new Set(inventory.links.map((link) => link.url));
		output.results = previous.results.filter((result) => result.outcome === 'reachable' && urls.has(result.url));
	}
	fs.mkdirSync(path.dirname(options.output), { recursive: true });
	function save() {
		output.results.sort((a, b) => a.url.localeCompare(b.url, 'en'));
		output.summary = Object.fromEntries(
			['reachable', 'broken', 'blocked', 'timeout', 'network', 'http-other'].map((key) => [key, output.results.filter((item) => item.outcome === key).length]),
		);
		output.completed = output.results.length;
		fs.writeFileSync(options.output, JSON.stringify(output, null, 2) + '\n');
	}
	save();
	if (options.inventoryOnly) {
		console.log(JSON.stringify({ files: inventory.files, occurrences: inventory.occurrences, urls: inventory.links.length, output: options.output }));
		return;
	}
	const done = new Set(output.results.map((result) => result.url));
	const queue = inventory.links.filter((item) => !done.has(item.url)).slice(0, options.limit);
	const busy = new Set();
	const nextRequest = new Map();
	let active = 0;
	await new Promise((resolve, reject) => {
		function schedule() {
			if (!queue.length && active === 0) return resolve();
			while (active < options.concurrency) {
				const index = queue.findIndex((item) => !busy.has(new URL(item.url).origin));
				if (index === -1) return;
				const [item] = queue.splice(index, 1);
				const origin = new URL(item.url).origin;
				busy.add(origin);
				active++;
				checkUrl(item.url, {
					...options,
					reserve: async () => {
						await sleep(Math.max(0, (nextRequest.get(origin) || 0) - Date.now()));
						nextRequest.set(origin, Date.now() + options.delayMs);
					},
				})
					.then((result) => {
						output.results.push(result);
						save();
						console.log(
							JSON.stringify({
								completed: output.completed,
								total: inventory.links.length,
								url: item.url,
								outcome: result.outcome,
								status: result.attempts.at(-1).status ?? result.attempts.at(-1).code,
							}),
						);
					})
					.catch(reject)
					.finally(() => {
						busy.delete(origin);
						active--;
						schedule();
					});
			}
		}
		schedule();
	});
	output.finishedAt = new Date().toISOString();
	save();
	console.log(JSON.stringify({ completed: output.completed, total: inventory.links.length, summary: output.summary, output: options.output }));
	// Review failures manually; transient/anti-bot statuses never silently become CI failures.
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main(process.argv.slice(2));
