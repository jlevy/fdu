// TypeScript definitions for VizDoc — Standalone Multi-Scale Retina Document Rendering Engine.
// Covers vizdoc-ir/1, physical-pixel LodPolicy, SurfaceBudget, L1 CardAtlas, L2 FitStrip,
// L3 TileRibbon, and L4 DomReader helpers for standalone or metabrowser-plugin hosts.

export type DocKind = "doc" | "code" | "data";
export type ElementClass =
  | "title"
  | "frontmatter"
  | "heading"
  | "codeLandmark"
  | "table"
  | "diagram"
  | "prose"
  | "code";
export type LodPresetKey = "retina" | "ultra" | "sketch";
export type RenderMode = "omit" | "sketch" | "blend" | "text";
export type MetaTone = "ok" | "warn" | "danger" | "accent" | "neutral";
export type BudgetPool = "atlas" | "tile" | "fit";

export interface DocDescriptor {
  id?: string | number;
  name?: string;
  n?: string;
  path?: string;
  p?: string;
  kind?: DocKind;
  cat?: string;
  ft?: string;
  loc?: number;
  bytes?: number;
  b?: number;
  sc?: number;
  doc?: Array<[number, number, number, string]>;
  syms?: Array<[number, number, number, string]>;
  dat?: Record<string, unknown>;
  lead?: string;
  isDag?: boolean;
  contentStamp?: string;
}

export interface MetaField {
  key: string;
  value: string;
  tone: MetaTone;
}

export interface DocBlock {
  kind: string;
  l0: number;
  l1: number;
  weight: number;
  baseH: number;
  level?: number;
  lang?: string;
  text?: string;
  lines?: Array<string | [number, number, boolean, string]>;
  headers?: string[];
  rows?: string[][];
  colCount?: number;
  fields?: MetaField[];
  hasLandmark?: boolean;
  hasAlert?: boolean;
  symCode?: number;
}

export interface DisplayList {
  schema: "vizdoc-ir/1";
  complete: boolean;
  docId: string;
  kind: DocKind;
  ft: string;
  totalLines: number;
  totalBaseH: number;
  parseMs: number;
  meta: {
    name: string;
    path: string;
    kind: DocKind;
    ft: string;
    totalLines: number;
    byteLen: number;
    fields: MetaField[];
    stats: {
      headings: number;
      tables: number;
      codeBlocks: number;
      images: number;
      symbols: number;
      alerts: number;
    };
  };
  blocks: DocBlock[];
  lineIndex: Float32Array;
  lineToY(line: number, zoom?: number): number;
  yToLine(y: number, zoom?: number): number;
  findBlockRangeForY(y0: number, y1: number, zoom?: number): [number, number];
}

export interface ElementRule {
  sketchPhysPx: number;
  textPhysPx: number;
}

export interface LodResolution {
  mode: RenderMode;
  textAlpha: number;
  sketchAlpha: number;
  physPx: number;
}

export interface LodPolicyOptions {
  preset?: LodPresetKey;
  rules?: Partial<Record<ElementClass, Partial<ElementRule>>>;
  rampPhysPx?: number;
  minLinePitchPx?: number;
  dpr?: number;
}

export interface LodPolicy {
  preset: LodPresetKey;
  label: string;
  dpr: number;
  rampPhysPx: number;
  minLinePitchPx: number;
  rules: Record<ElementClass, ElementRule>;
  resolve(elementClass: ElementClass, cssFontPx: number, zoom?: number): LodResolution;
  setRule(elementClass: ElementClass, patch: Partial<ElementRule>): LodPolicy;
  cloneWith(patch?: LodPolicyOptions): LodPolicy;
  toJSON(): Required<LodPolicyOptions>;
  hash(): string;
}

export interface SurfaceBudgetLimits {
  atlasBytes?: number;
  tileBytes?: number;
  fitBytes?: number;
}

export interface SurfaceBudgetStats {
  atlasBytes: number;
  tileBytes: number;
  fitBytes: number;
  totalBytes: number;
  atlasCount: number;
  tileCount: number;
  fitCount: number;
  evictions: number;
  caps: { atlas: number; tile: number; fit: number };
}

export interface SurfaceBudget {
  get<T = unknown>(pool: BudgetPool, key: string): T | null;
  put(pool: BudgetPool, key: string, surface: unknown, bytes: number, onEvict?: (key: string) => void): boolean;
  delete(pool: BudgetPool, key: string): boolean;
  clearPool(pool: BudgetPool): void;
  clearAll(): void;
  dispose(): void;
  stats(): SurfaceBudgetStats;
}

export interface ThemePalette {
  isDark?: boolean;
  fontSans?: string;
  fontSerif?: string;
  fontMono?: string;
  surface?: string;
  surfaceRaised?: string;
  bg?: string;
  border?: string;
  borderStrong?: string;
  borderSubtle?: string;
  text?: string;
  textMeta?: string;
  textMuted?: string;
  accent?: string;
  accentSoft?: string;
  codeBg?: string;
  statusError?: string;
  statusWarn?: string;
  statusOk?: string;
  [token: string]: unknown;
}

export interface LineWindow {
  topLine: number;
  bottomLine: number;
  totalLines: number;
}

export interface FitStripGeom {
  contentTop: number;
  contentBottom: number;
  totalLines: number;
  rasterMs: number;
  cacheHit: boolean;
}

export interface TileResult {
  surface: HTMLCanvasElement | OffscreenCanvas;
  bytes: number;
  rasterMs: number;
  cacheHit?: boolean;
  key?: string;
}

export interface TileRibbonHandle {
  setDoc(dl: DisplayList, opts?: { accentColor?: string; theme?: ThemePalette; lodPolicy?: LodPolicy }): void;
  setZoom(nextZoom: number, anchorLine?: number): void;
  getZoom(): number;
  setLodPolicy(policy: LodPolicy): void;
  setTheme(nextTheme: ThemePalette, nextAccent?: string): void;
  setLineWindow(win: LineWindow): void;
  resize(): void;
  getTelemetry(): {
    zoom: number;
    zoomBucket: number;
    visibleTiles: number;
    cachedTiles: number;
    lastCompositeMs: number;
    virtualHeight: number;
  };
  cancelPending(): void;
  dispose(): void;
  destroy(): void;
}

export interface DomSectionSpec {
  startIdx: number;
  endIdx: number;
  l0: number;
  l1: number;
  estHeightPx: number;
}

export interface CardAtlas {
  pageSize: number;
  beginFrame(activeMipStep?: number, ownerId?: string): void;
  drawCard(
    ctx: CanvasRenderingContext2D,
    destX: number,
    destY: number,
    destW: number,
    destH: number,
    docKey: string,
    mipStep: number,
    cacheKey: string,
    dpr: number,
    drawBaseFn: (ctx: CanvasRenderingContext2D, w: number, h: number, mipStep: number) => void,
    onDirty?: () => void
  ): boolean;
  cancelPending(): void;
  invalidate(): void;
  dispose(): void;
  stats(): { pages: number; slots: number; pending: number };
}

export interface VizDocRegistry {
  budget: SurfaceBudget;
  telemetry: Record<string, number>;
  atlas: CardAtlas;
  getDisplayList(docDesc: DocDescriptor, rawText?: string | null): DisplayList;
  getAtlas(): CardAtlas;
  getTelemetry(): Record<string, unknown>;
  clear(): void;
  dispose(): void;
}

export const SCHEMA_VERSION: "vizdoc-ir/1";
export const TEXT_NODE_MAX_LENGTH: number;
export const SYNTAX_HIGHLIGHT_MAX_BYTES: number;
export const MARKDOWN_SECTION_LINES: number;
export const TILE_CSS_HEIGHT: number;
export const MAX_CACHED_TILES: number;
export const MAX_DISPLAY_LISTS: number;
export const DEFAULT_BUDGET_LIMITS: Readonly<{ atlasBytes: number; tileBytes: number; fitBytes: number }>;
export const MIP_STEPS: readonly number[];
export const ZOOM_BUCKET_RATIO: number;
export const ELEMENT_CLASSES: readonly ElementClass[];
export const LOD_PRESETS: Readonly<Record<LodPresetKey, unknown>>;
export const TINT: Readonly<Record<string, number>>;

export const metrics: {
  ratios: { mono: number; sans: number; serif: number };
  calibrate(fontMap: { mono?: string; sans?: string; serif?: string }): void;
  clipMicro(str: string, maxW: number, pxSize: number, familyKind?: "mono" | "sans" | "serif" | boolean): string;
};

export function createLodPolicy(presetOrOpt?: LodPresetKey | LodPolicyOptions, explicitDpr?: number): LodPolicy;
export function createSurfaceBudget(limits?: SurfaceBudgetLimits): SurfaceBudget;
export function createCardAtlas(budget: SurfaceBudget, telemetry?: Record<string, number> | null, opts?: Record<string, unknown>): CardAtlas;
export function createTileCache(registry: VizDocRegistry, opts?: Record<string, unknown>): {
  maxTiles: number;
  getTile(dl: DisplayList, tileIdx: number, tileCssW: number, zoomBucket: number, theme: ThemePalette, lodPolicy: LodPolicy, extraOpts?: Record<string, unknown>): TileResult | null;
  activeCount(): number;
  clear(): void;
};
export function buildDisplayList(docDesc: DocDescriptor, rawText?: string | null): DisplayList;
export function createRegistry(opts?: { budgetLimits?: SurfaceBudgetLimits; maxDisplayLists?: number; atlasOpts?: Record<string, unknown> }): VizDocRegistry;
export function renderFitStrip(canvas: HTMLCanvasElement | OffscreenCanvas, displayList: DisplayList, theme: ThemePalette, lodPolicy: LodPolicy, opts?: Record<string, unknown>): FitStripGeom | null;
export function renderRetinaTile(displayList: DisplayList, tileIdx: number, tileCssW: number, zoom: number, theme: ThemePalette, lodPolicy: LodPolicy, opts?: Record<string, unknown>): TileResult | null;
export function mountTileRibbon(container: HTMLElement, opts?: Record<string, unknown>): TileRibbonHandle | null;
export function quantizeZoomBucket(zoom: number): number;
export function zoomForBucket(bucket: number): number;
export function selectMipStep(scaleFactor: number): number;
export function splitTextChunks(text: string, maxCodeUnits?: number): string[];
export function groupMarkdownSections(displayList: DisplayList, targetLines?: number): DomSectionSpec[];
