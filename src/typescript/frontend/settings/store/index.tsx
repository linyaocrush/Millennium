import { useCallback, useEffect, useRef, useState } from 'react';
import { ConfirmModal, DialogButton, Field, pluginSelf, showModal, Toggle } from '@steambrew/sdk';
import { FaStore } from 'react-icons/fa';
import { backend } from '../../utils/ffi';
import { formatString, locale, tryResolveLocale } from '../../utils/localization-manager';
import { useMillenniumState, useUpdateConfig } from '../../utils/config-provider';
import { settingsClasses } from '../../utils/classes';
import { GetUnmetRequirements } from '../../utils/dependencies';
import { ChangeActiveTheme, UIReloadProps } from '../themes/ThemeComponent';
import type { InstallStartResponse } from '../../types';
import type { StoreDetailResponse, StoreInstalled, StoreItem, StoreKind, StoreOperation } from './types';
import { filterStoreItems, operationForItem, reconcileStoreItems, unlistedInstalledPlugins, type StoreFilter, type StoreSort } from './model';
import { StoreImage, StoreLink, StoreReadme } from './Readme';
import { monitorStoreOperation } from './operations';
import { storeStyles } from './styles';

const buttonClass = `MillenniumButton ${settingsClasses.SettingsDialogButton}`;

function AssociateRepository({ installed, onSave }: { installed: StoreInstalled; onSave: (input: string) => void }) {
	const [input, setInput] = useState(installed.owner && installed.repo ? `${installed.owner}/${installed.repo}` : '');
	return (
		<ConfirmModal
			strTitle={locale.storeAssociate}
			strDescription={locale.storeAssociateDescription}
			strOKButtonText={locale.storeAssociate}
			strCancelButtonText={locale.strNeverMind}
			onOK={() => onSave(input)}
		>
			<label>
				{locale.storeGithubRepository}
				<input autoFocus value={input} onChange={(event) => setInput(event.target.value)} maxLength={250} />
			</label>
		</ConfirmModal>
	);
}

export function StoreViewModal() {
	const [kind, setKind] = useState<StoreKind>('theme');
	const [catalog, setCatalog] = useState<StoreItem[]>([]);
	const [sources, setSources] = useState<StoreItem[]>([]);
	const [installed, setInstalled] = useState<StoreInstalled[]>([]);
	const [operations, setOperations] = useState<StoreOperation[]>([]);
	const [query, setQuery] = useState('');
	const [sort, setSort] = useState<StoreSort>('popular');
	const [filter, setFilter] = useState<StoreFilter>('all');
	const [tag, setTag] = useState('');
	const [github, setGithub] = useState('');
	const [error, setError] = useState('');
	const [statusError, setStatusError] = useState('');
	const [loading, setLoading] = useState(true);
	const [busy, setBusy] = useState(false);
	const [detail, setDetail] = useState<StoreDetailResponse | null>(null);
	const [detailLoading, setDetailLoading] = useState(false);
	const mounted = useRef(true);
	const request = useRef(0);
	const detailRequest = useRef(0);
	const statusPending = useRef(false);
	const config = useMillenniumState();
	const updateConfig = useUpdateConfig();

	const syncStatus = useCallback(async () => {
		if (statusPending.current) return;
		statusPending.current = true;
		try {
			const response = await backend.store.status();
			if (!mounted.current) return;
			setInstalled(response.items);
			setOperations(response.operations);
			setStatusError(response.error ? `${locale.storeStatusError} ${response.error}` : '');
			for (const operation of response.operations) {
				if (!operation.isComplete) monitorStoreOperation(operation.opId, operation.id, !!operation.update, syncStatus);
			}
		} catch (failure) {
			if (mounted.current) setStatusError(`${locale.storeStatusError} ${String(failure)}`);
		} finally {
			statusPending.current = false;
		}
	}, []);

	const refresh = useCallback(
		async (force: boolean) => {
			const version = ++request.current;
			setLoading(true);
			setError('');
			const [listing, updates] = await Promise.allSettled([backend.store.list(kind, force), backend.store.checkUpdates(kind, force)]);
			if (!mounted.current || request.current !== version) return;
			const errors: string[] = [];
			if (listing.status === 'fulfilled') {
				setCatalog(listing.value.items);
				if (listing.value.error) errors.push(`${locale.storeCatalogError} ${listing.value.error}`);
				else if (listing.value.stale) errors.push(locale.storeCached);
			} else errors.push(`${locale.storeCatalogError} ${String(listing.reason)}`);
			if (updates.status === 'fulfilled') {
				setSources(updates.value.items);
				if (updates.value.error) errors.push(`${locale.storeUpdateCheckError} ${updates.value.error}`);
			} else errors.push(`${locale.storeUpdateCheckError} ${String(updates.reason)}`);
			setError(errors.join(' · '));
			setLoading(false);
			void syncStatus();
		},
		[kind, syncStatus],
	);

	useEffect(() => {
		mounted.current = true;
		void syncStatus();
		const timer = setInterval(() => {
			void syncStatus();
		}, 2000);
		return () => {
			mounted.current = false;
			++request.current;
			++detailRequest.current;
			clearInterval(timer);
		};
	}, [syncStatus]);

	useEffect(() => {
		++detailRequest.current;
		setDetail(null);
		setDetailLoading(false);
		setCatalog([]);
		setSources([]);
		setTag('');
		void refresh(false);
	}, [refresh, config?.general.storeIncludePrereleases]);

	const run = async (start: () => Promise<InstallStartResponse>, name: string, update = false) => {
		setBusy(true);
		setError('');
		try {
			const result = await start();
			if (!result.success || !result.started || result.opId === undefined) throw new Error(result.error || result.message || locale.storeOperationFailed);
			monitorStoreOperation(result.opId, name, update, () => {
				if (mounted.current) {
					void syncStatus();
					void refresh(false);
				}
			});
			void syncStatus();
		} catch (failure) {
			if (mounted.current) setError(`${locale.storeOperationFailed} ${String(failure)}`);
		} finally {
			if (mounted.current) setBusy(false);
		}
	};

	const openDetail = async (item: StoreItem) => {
		const version = ++detailRequest.current;
		setDetailLoading(true);
		setError('');
		try {
			const response = await backend.store.detail(item.kind, item.id, false);
			if (mounted.current && version === detailRequest.current) setDetail(response);
		} catch (failure) {
			if (mounted.current) setError(`${locale.storeDetailError} ${String(failure)}`);
		} finally {
			if (mounted.current && version === detailRequest.current) setDetailLoading(false);
		}
	};

	const activate = async (item: StoreItem) => {
		try {
			if (item.kind === 'theme') {
				const themes = await backend.themes.getThemes();
				const theme = themes.find((candidate) => candidate.native === item.localName);
				if (!theme) throw new Error(locale.storeStatusError);
				await ChangeActiveTheme(theme.native, UIReloadProps.Prompt, theme.data);
			} else {
				const plugins = await backend.plugins.getPlugins();
				const plugin = plugins.find((candidate) => candidate.data.name === (item.pluginName || item.localName));
				if (!plugin) throw new Error(locale.storeStatusError);
				if (plugin.data.useBackend !== false && plugin.data.backendType !== 'lua') throw new Error(locale.storeLegacyPlugin);
				const unmet = GetUnmetRequirements(plugin.data.requires, plugins);
				if (unmet.length) throw new Error(formatString(locale.pluginRequirementsTooltip, unmet.join(', ')));
				showModal(
					<ConfirmModal
						strTitle={locale.optionReloadRequired}
						strDescription={locale.optionPluginNeedsReload}
						strOKButtonText={locale.optionReloadNow}
						onOK={() => {
							void backend.plugins
								.togglePlugin(JSON.stringify([{ plugin_name: plugin.data.name, enabled: true }]))
								.catch((failure) => setError(String(failure)));
						}}
					/>,
					pluginSelf.mainWindow,
					{ bNeverPopOut: false },
				);
			}
			void syncStatus();
		} catch (failure) {
			setError(String(failure));
		}
	};

	const associate = (entry: StoreInstalled) => {
		showModal(
			<AssociateRepository
				installed={entry}
				onSave={(input) => {
					void backend.store
						.associate(entry.kind, entry.localName, input)
						.then((result) => {
							if (!result.success) throw new Error(result.error || result.message || locale.storeOperationFailed);
							void refresh(true);
							void syncStatus();
						})
						.catch((failure) => setError(String(failure)));
				}}
			/>,
			pluginSelf.mainWindow,
			{ bNeverPopOut: true },
		);
	};

	const items = reconcileStoreItems(catalog, sources, installed, kind);
	const displayed = filterStoreItems(items, query, filter, tag, sort);
	const unlisted = kind === 'plugin' ? unlistedInstalledPlugins(catalog, installed) : [];
	const tags = [...new Set(items.flatMap((item) => item.tags))].sort((left, right) => left.localeCompare(right));
	const selected = detail ? (items.find((item) => item.id === detail.id) ?? detail) : null;

	const actions = (item: StoreItem) => {
		const operation = operationForItem(item, operations);
		const installing = !!operation && !operation.isComplete;
		return (
			<>
				<div className="MillenniumStore_Actions">
					{!item.installed && (
						<DialogButton
							className={buttonClass}
							disabled={busy || installing}
							onClick={() => {
								void run(() => backend.store.install(item.kind, item.id), item.name);
							}}
						>
							{installing ? locale.storeInstalling : locale.storeInstall}
						</DialogButton>
					)}
					{item.installed && item.updateAvailable && (
						<DialogButton
							className={buttonClass}
							disabled={busy || installing}
							onClick={() => {
								void run(() => backend.store.update(item.id), item.name, true);
							}}
						>
							{installing ? locale.storeUpdating : locale.storeUpdate}
						</DialogButton>
					)}
					{item.installed && (
						<DialogButton
							className={buttonClass}
							disabled={installing || (item.kind === 'plugin' && item.enabled)}
							onClick={() => {
								void activate(item);
							}}
						>
							{item.kind === 'theme' ? locale.storeUseTheme : item.enabled ? locale.storeEnabled : locale.storeEnable}
						</DialogButton>
					)}
				</div>
				{installing && (
					<div role="status">
						<progress max={100} value={Math.max(0, Math.min(100, operation.progress))} aria-label={locale.storeInstalling} />
						<div>{tryResolveLocale(operation.status)}</div>
					</div>
				)}
				{operation?.isComplete && operation.success === false && (
					<div role="alert">
						{locale.storeOperationFailed} {tryResolveLocale(operation.error || operation.status)}
					</div>
				)}
			</>
		);
	};

	return (
		<section className="MillenniumStore" aria-label={locale.settingsPanelStore}>
			<style>{storeStyles}</style>
			<div className="MillenniumStore_Toolbar">
				<FaStore aria-hidden="true" />
				<DialogButton className={buttonClass} aria-pressed={kind === 'theme'} onClick={() => setKind('theme')}>
					{locale.storeThemes}
				</DialogButton>
				<DialogButton className={buttonClass} aria-pressed={kind === 'plugin'} onClick={() => setKind('plugin')}>
					{locale.storePlugins}
				</DialogButton>
				<DialogButton
					className={buttonClass}
					disabled={loading}
					onClick={() => {
						void refresh(true);
					}}
				>
					{locale.storeRefresh}
				</DialogButton>
			</div>
			{(error || statusError) && (
				<div className="MillenniumStore_Error" role="alert">
					{error}
					{error && statusError ? ' · ' : ''}
					{statusError}
				</div>
			)}
			{detailLoading && <p role="status">{locale.storeLoading}</p>}
			{detail && selected ? (
				<>
					<DialogButton
						className={buttonClass}
						onClick={() => {
							++detailRequest.current;
							setDetail(null);
						}}
					>
						{locale.storeBack}
					</DialogButton>
					<h2>{detail.name}</h2>
					<p>{detail.description}</p>
					<div className="MillenniumStore_Meta">
						<span>{detail.author}</span>
						<span>{formatString(locale.storeDownloads, detail.downloads.toLocaleString())}</span>
						{!detail.official && <strong>{locale.storeUnreviewed}</strong>}
					</div>
					{actions(selected)}
					<p className="MillenniumStore_Actions">
						<StoreLink href={detail.webUrl}>{locale.storeWebsite}</StoreLink>
						<StoreLink href={detail.githubUrl}>{locale.storeGithubRepository}</StoreLink>
					</p>
					{detail.readmeError && (
						<div className="MillenniumStore_Error" role="alert">
							{locale.storeDetailError} {detail.readmeError}
						</div>
					)}
					{detail.readme ? <StoreReadme markdown={detail.readme} baseUrl={detail.readmeBaseUrl} /> : !detail.readmeError && <p>{locale.storeNoReadme}</p>}
				</>
			) : (
				<>
					<div className="MillenniumStore_Github">
						<label htmlFor="millennium-store-github">{locale.storeGithubRepository}</label>
						<input
							id="millennium-store-github"
							value={github}
							onChange={(event) => setGithub(event.target.value)}
							placeholder={locale.storeGithubPlaceholder}
							maxLength={250}
						/>
						<DialogButton
							className={buttonClass}
							disabled={busy || !github.trim()}
							onClick={() => {
								void run(() => backend.store.addGithub(github.trim()), github.trim());
							}}
						>
							{locale.storeAddGithub}
						</DialogButton>
					</div>
					<p className="MillenniumStore_Description">{locale.storeGithubWarning}</p>
					<div className="MillenniumStore_Controls">
						<label>
							{locale.storeSearch}
							<input type="search" value={query} onChange={(event) => setQuery(event.target.value)} placeholder={locale.storeSearchPlaceholder} />
						</label>
						<label>
							{locale.strSortBy}
							<select value={sort} onChange={(event) => setSort(event.target.value as StoreSort)}>
								<option value="popular">{locale.storePopular}</option>
								<option value="newest">{locale.storeNewest}</option>
								<option value="name">{locale.sortOrderName}</option>
							</select>
						</label>
						<label>
							{locale.storeFilter}
							<select value={filter} onChange={(event) => setFilter(event.target.value as StoreFilter)}>
								<option value="all">{locale.storeAll}</option>
								<option value="installed">{locale.storeInstalled}</option>
								<option value="uninstalled">{locale.storeNotInstalled}</option>
							</select>
						</label>
						<label>
							{locale.storeTags}
							<select value={tag} onChange={(event) => setTag(event.target.value)}>
								<option value="">{locale.storeAllTags}</option>
								{tags.map((value) => (
									<option key={value} value={value}>
										{value}
									</option>
								))}
							</select>
						</label>
					</div>
					{loading && <p role="status">{locale.storeLoading}</p>}
					{!loading && displayed.length === 0 && <p>{locale.storeNoResults}</p>}
					<div className="MillenniumStore_Grid">
						{displayed.map((item) => (
							<article key={item.id} className="MillenniumStore_Card">
								<button
									className="MillenniumStore_Title"
									onClick={() => {
										void openDetail(item);
									}}
								>
									<StoreImage src={item.image} alt={item.name} />
									<h3>{item.name}</h3>
								</button>
								<div className="MillenniumStore_Meta">
									<span>{item.author}</span>
									<span>{formatString(locale.storeDownloads, item.downloads.toLocaleString())}</span>
								</div>
								<p className="MillenniumStore_Description">{item.description}</p>
								{!item.official && <strong>{locale.storeUnreviewed}</strong>}
								<div className="MillenniumStore_Meta">
									{item.tags.map((value) => (
										<span className="MillenniumStore_Tag" key={value}>
											{value}
										</span>
									))}
								</div>
								{actions(item)}
							</article>
						))}
					</div>
					{unlisted.length > 0 && (
						<section className="MillenniumStore_Unlisted">
							<h3>{locale.storeUnlistedPlugins}</h3>
							<p>{locale.storeUnlistedDescription}</p>
							{unlisted.map((entry) => (
								<div className="MillenniumStore_UnlistedItem" key={entry.localName}>
									<span>
										{entry.name || entry.pluginName} · {locale.storeUnreviewed}
									</span>
									<DialogButton className={buttonClass} onClick={() => associate(entry)}>
										{locale.storeAssociate}
									</DialogButton>
								</div>
							))}
						</section>
					)}
					<Field label={locale.storeInstallNotifications}>
						<Toggle
							value={config?.general.storeInstallNotifications !== false}
							onChange={(value) =>
								updateConfig((draft) => {
									draft.general.storeInstallNotifications = value;
								})
							}
						/>
					</Field>
					<Field label={locale.storeIncludePrereleases} description={locale.storeIncludePrereleasesDescription}>
						<Toggle
							value={config?.general.storeIncludePrereleases === true}
							onChange={(value) =>
								updateConfig((draft) => {
									draft.general.storeIncludePrereleases = value;
								})
							}
						/>
					</Field>
				</>
			)}
		</section>
	);
}
