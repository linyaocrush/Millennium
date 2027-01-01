import { createElement, Fragment, type ReactNode } from 'react';
import Markdown from 'markdown-to-jsx';
import { locale } from '../../utils/localization-manager';
import { parseReadmeBlocks, safeExternalUrl, safeImageUrl, type ReadmeBlock } from './readme-policy';

const ALLOWED_ELEMENTS = new Set([
	'div',
	'span',
	'p',
	'h1',
	'h2',
	'h3',
	'h4',
	'h5',
	'h6',
	'strong',
	'em',
	'del',
	's',
	'mark',
	'blockquote',
	'ul',
	'ol',
	'li',
	'pre',
	'code',
	'br',
	'hr',
	'table',
	'thead',
	'tbody',
	'tr',
	'th',
	'td',
	'sup',
]);

export function StoreImage({ src, alt, base }: { src: string; alt: string; base?: string }) {
	const safe = safeImageUrl(src, base);
	return safe ? <img src={safe} alt={alt} loading="lazy" decoding="async" referrerPolicy="no-referrer" /> : null;
}

export function StoreLink({ href, children, base }: { href: string; children: ReactNode; base?: string }) {
	const safe = safeExternalUrl(href, base);
	return safe ? (
		<a
			href={safe}
			rel="noopener noreferrer"
			target="_blank"
			onClick={(event) => {
				event.preventDefault();
				SteamClient.System.OpenInSystemBrowser(safe);
			}}
		>
			{children}
		</a>
	) : (
		<span>{children}</span>
	);
}

export function StoreReadme({ markdown, baseUrl }: { markdown: string; baseUrl: string }) {
	const renderMarkdown = (text: string) => (
		<Markdown
			options={{
				disableParsingRawHTML: true,
				forceBlock: true,
				createElement: (tag, attributes, ...children) => {
					const props = attributes as Record<string, unknown>;
					const key = attributes?.key;
					if (tag === 'a')
						return (
							<StoreLink key={key} href={typeof props.href === 'string' ? props.href : ''} base={baseUrl}>
								{children}
							</StoreLink>
						);
					if (tag === 'img')
						return (
							<StoreImage key={key} src={typeof props.src === 'string' ? props.src : ''} alt={typeof props.alt === 'string' ? props.alt : ''} base={baseUrl} />
						);
					if (typeof tag !== 'string' || !ALLOWED_ELEMENTS.has(tag)) return <Fragment key={key}>{children}</Fragment>;
					const safeProps: Record<string, unknown> = { key };
					if (tag === 'ol' && typeof props.start === 'number') safeProps.start = props.start;
					return createElement(tag, safeProps, ...children);
				},
			}}
		>
			{text}
		</Markdown>
	);
	const renderBlocks = (blocks: ReadmeBlock[]): ReactNode =>
		blocks.map((block, index) =>
			block.type === 'details' ? (
				<details key={index} open={block.open || undefined}>
					<summary>{block.summary || locale.storeReadmeDetails}</summary>
					{renderBlocks(block.children)}
				</details>
			) : (
				<Fragment key={index}>{renderMarkdown(block.text)}</Fragment>
			),
		);
	return <div className="MillenniumStore_Readme">{renderBlocks(parseReadmeBlocks(markdown, baseUrl))}</div>;
}
