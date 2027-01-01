export const storeStyles = `
.MillenniumStore { color: inherit; }
.MillenniumStore_Toolbar, .MillenniumStore_Actions, .MillenniumStore_Meta, .MillenniumStore_Github { display: flex; gap: 12px; align-items: center; flex-wrap: wrap; }
.MillenniumStore_Toolbar { margin: 0 0 20px; }
.MillenniumStore_Controls { display: grid; grid-template-columns: repeat(auto-fit,minmax(180px,1fr)); gap: 12px; margin: 16px 0; }
.MillenniumStore_Controls label { display: flex; flex-direction: column; gap: 8px; }
.MillenniumStore input, .MillenniumStore select { box-sizing: border-box; padding: 10px; border: 1px solid var(--gpSystemLightGrey,currentColor); border-radius: 3px; background: var(--gpSystemDarkGrey,inherit); color: inherit; font: inherit; min-width: 0; }
.MillenniumStore_Github input { flex: 1; min-width: 200px; }
.MillenniumStore_Grid { display: grid; grid-template-columns: repeat(auto-fill,minmax(250px,1fr)); gap: 16px; margin: 20px 0; }
.MillenniumStore_Card { border: 1px solid var(--gpSystemDarkGrey,currentColor); border-radius: 4px; padding: 16px; display: flex; flex-direction: column; gap: 12px; min-width: 0; background: var(--gpBackground-LightSoft,inherit); }
.MillenniumStore_Card img { width: 100%; max-height: 150px; object-fit: cover; border-radius: 3px; }
.MillenniumStore_Card h3, .MillenniumStore_Card p { margin: 0; overflow-wrap: anywhere; }
.MillenniumStore_Title { background: transparent; border: 0; padding: 0; color: inherit; font: inherit; text-align: left; cursor: pointer; }
.MillenniumStore_Card .MillenniumStore_Actions { margin-top: auto; }
.MillenniumStore_Meta, .MillenniumStore_Description { font-size: .9em; opacity: .85; }
.MillenniumStore_Tag { border: 1px solid currentColor; border-radius: 3px; padding: 2px 6px; font-size: .8em; }
.MillenniumStore_Error { border: 1px solid currentColor; padding: 14px; margin: 16px 0; overflow-wrap: anywhere; }
.MillenniumStore progress { width: 100%; accent-color: var(--gpColor-Blue,currentColor); }
.MillenniumStore_Readme { overflow-wrap: anywhere; line-height: 1.6; }
.MillenniumStore_Readme img { max-width: 100%; height: auto; }
.MillenniumStore_Readme pre { overflow-x: auto; padding: 12px; background: var(--gpSystemDarkGrey,inherit); }
.MillenniumStore_Readme table { border-collapse: collapse; display: block; max-width: 100%; overflow: auto; }
.MillenniumStore_Readme th, .MillenniumStore_Readme td { border: 1px solid currentColor; padding: 6px 10px; }
.MillenniumStore_Readme summary { cursor: pointer; padding: 8px 0; }
.MillenniumStore_Unlisted { border-top: 1px solid currentColor; margin-top: 24px; padding-top: 16px; }
.MillenniumStore_UnlistedItem { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 12px 0; }
`;
