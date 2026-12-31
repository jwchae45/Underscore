-- Written by version 1.0.0-beta.1.
BEGIN TRANSACTION;
CREATE TABLE captures (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  paper_key TEXT NOT NULL,
  page INTEGER NOT NULL,
  region_x REAL NOT NULL,
  region_y REAL NOT NULL,
  region_w REAL NOT NULL,
  region_h REAL NOT NULL,
  window_x REAL NOT NULL,
  window_y REAL NOT NULL,
  window_w REAL NOT NULL,
  window_h REAL NOT NULL,
  name TEXT NOT NULL,
  visible INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
INSERT INTO "captures" VALUES('440f9a90-95e4-4f60-a691-95664cf69f42','73c55bb7-d7d6-4b1f-bae0-c1b6aec67978','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',1,70.0,70.0,200.0,60.0,20.0,20.0,300.0,90.0,'Capture 1',1,'2026-12-31T02:47:37.246936392Z','2026-12-31T02:47:37.246936392Z');
CREATE TABLE download_jobs (
  paper_key TEXT PRIMARY KEY,
  status TEXT NOT NULL CHECK (status IN ('done', 'no_oa', 'error')),
  source TEXT,
  last_error TEXT,
  no_oa_reason TEXT,
  delivered_license TEXT,
  pdf_sha256 TEXT,
  updated_at TEXT NOT NULL
);
CREATE TABLE extractions (
  paper_key TEXT PRIMARY KEY,
  bibliography TEXT NOT NULL,
  citation_locations TEXT NOT NULL,
  sections TEXT NOT NULL,
  figures TEXT NOT NULL,
  links TEXT NOT NULL DEFAULT '[]',
  floats TEXT NOT NULL DEFAULT '[]',
  resolution TEXT NOT NULL CHECK (resolution IN ('not_attempted', 'interrupted', 'completed')),
  resolution_error_code TEXT,
  semantic_scholar_asked INTEGER NOT NULL DEFAULT 0,
  -- Which version of the PDF reader the row is from.
  reader INTEGER NOT NULL DEFAULT 1,
  updated_at TEXT NOT NULL
);
INSERT INTO "extractions" VALUES('local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983','[]','[]','[]','[]','[]','[]','not_attempted',NULL,0,13,'2026-12-31T02:47:37.305966423Z');
CREATE TABLE figure_edits (
  id TEXT PRIMARY KEY,
  paper_key TEXT NOT NULL,
  page INTEGER NOT NULL,
  -- Each a box in JSON: as it was read, NULL for a new one, and as it is now, NULL when it is none.
  original TEXT,
  rect TEXT,
  created_at TEXT NOT NULL
);
CREATE TABLE formulas (
  -- As in `texts`.
  file TEXT NOT NULL,
  page INTEGER NOT NULL,
  -- A JSON list: the box of each in points, whether it stands on a line of its own, and its LaTeX
  -- once it is read.
  found TEXT NOT NULL,
  -- A JSON list of the pictures, tables and captions with their boxes in points.
  regions TEXT NOT NULL,
  PRIMARY KEY (file, page)
);
CREATE TABLE graph_cache (
  root_paper_key TEXT PRIMARY KEY,
  nodes TEXT NOT NULL,
  edges TEXT NOT NULL,
  computed_at TEXT NOT NULL
);
CREATE TABLE highlights (
  id TEXT PRIMARY KEY,
  paper_key TEXT NOT NULL,
  page INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('text', 'area', 'freeform')),
  anchor TEXT NOT NULL,
  color_id TEXT NOT NULL CHECK (color_id IN ('H1', 'H2', 'H3', 'H4', 'H5')),
  -- Text highlights have a note, areas and pen strokes a name.
  note_text TEXT,
  name TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
INSERT INTO "highlights" VALUES('386e9413-019f-4ef4-b1ca-592588bc8663','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',1,'text','[{"h":12.0,"w":100.0,"x":72.0,"y":72.0}]','H2','A comment',NULL,'2026-12-31T02:47:37.165477714Z','2026-12-31T02:47:37.175784588Z');
INSERT INTO "highlights" VALUES('f5e29385-3758-4b7c-bb2c-2f746096df08','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',1,'freeform','{"path":[{"x":80.0,"y":200.0},{"x":120.0,"y":220.0}],"pen":{"nib":"round","weight":4.0}}','H1',NULL,'Pen 1','2026-12-31T02:47:37.188088369Z','2026-12-31T02:47:37.188088369Z');
CREATE TABLE local_papers (
  paper_key TEXT PRIMARY KEY,
  is_local_only INTEGER NOT NULL DEFAULT 1,
  -- Of the PDF as it was added, so the same file is recognised under any key.
  sha256 TEXT,
  identity_doi TEXT,
  identity_arxiv_id TEXT,
  identity_title TEXT,
  identity_authors TEXT NOT NULL DEFAULT '[]',
  identity_year INTEGER,
  identity_venue TEXT,
  -- A JSON object of those of the above that the user wrote, which nothing else changes.
  edits TEXT NOT NULL DEFAULT '{}',
  imported_at TEXT NOT NULL,
  -- Its title was searched for among the lines of its first page.
  is_searched INTEGER NOT NULL DEFAULT 0
);
INSERT INTO "local_papers" VALUES('local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',1,'1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',NULL,NULL,'text','[]',NULL,NULL,'{}','2026-12-31T02:47:37.02130106Z',0);
CREATE TABLE meanings (
  -- As in `texts`.
  file TEXT NOT NULL,
  page INTEGER NOT NULL,
  -- A JSON list: the first and the last printed line of each passage in the text of the page.
  passages TEXT NOT NULL,
  -- One after the other, with a signed byte for each number.
  vectors BLOB NOT NULL,
  -- Vectors of two models cannot be compared.
  model TEXT NOT NULL,
  PRIMARY KEY (file, page)
);
CREATE TABLE ocr_pages (
  -- As in `texts`.
  file TEXT NOT NULL,
  page INTEGER NOT NULL,
  model TEXT NOT NULL,
  -- A JSON list of the lines in the order of reading: the corners in points, clockwise from where
  -- the text begins, and each letter with where it begins and ends in the line, from 0 to 1, and
  -- how sure the model was of it. Then the words that the correction reads in another way.
  lines TEXT NOT NULL,
  read_at TEXT NOT NULL,
  PRIMARY KEY (file, page)
);
CREATE TABLE openalex_ledger (
  day TEXT PRIMARY KEY,
  credits_spent INTEGER NOT NULL DEFAULT 0,
  usd_spent REAL NOT NULL DEFAULT 0,
  requests INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL
);
CREATE TABLE openalex_works (
  openalex_id TEXT PRIMARY KEY,
  payload TEXT NOT NULL,
  fetched_at TEXT NOT NULL
);
CREATE TABLE paper_links (
  arxiv_id TEXT PRIMARY KEY,
  repository TEXT,
  site TEXT,
  asked_at TEXT NOT NULL
);
CREATE TABLE paper_openings (
  paper_key TEXT PRIMARY KEY,
  times INTEGER NOT NULL,
  opened_at TEXT NOT NULL
);
CREATE TABLE papers_in_notion (
  paper_key TEXT PRIMARY KEY,
  -- Null while the paper waits to be brought there.
  page_id TEXT,
  -- Of the PDF that is there.
  sha256 TEXT NOT NULL DEFAULT '',
  -- What was written into the other columns, as JSON.
  properties TEXT NOT NULL DEFAULT ''
);
CREATE TABLE papers_refused (
  paper_key TEXT PRIMARY KEY,
  bytes INTEGER NOT NULL,
  is_told INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE project_references (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  paper_key TEXT NOT NULL,
  title TEXT NOT NULL,
  authors TEXT NOT NULL,
  year INTEGER,
  openalex_id TEXT,
  doi TEXT,
  -- These four are what the text of the entry says.
  kind TEXT,
  venue TEXT,
  url TEXT,
  is_parsed INTEGER NOT NULL DEFAULT 0,
  page_notation TEXT NOT NULL,
  origin TEXT NOT NULL CHECK (origin IN ('pdf', 'openalex', 'user')),
  is_hidden INTEGER NOT NULL DEFAULT 0,
  source_ordinal INTEGER,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
INSERT INTO "project_references" VALUES('86304040-8b0f-4e06-b389-829eab4b1eae','73c55bb7-d7d6-4b1f-bae0-c1b6aec67978','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983','A cited paper','[]',2020,NULL,'10.1000/182',NULL,NULL,NULL,0,'1','user',0,NULL,'2026-12-31T02:47:37.25643922Z','2026-12-31T02:47:37.25643922Z');
CREATE TABLE project_tabs (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  paper_key TEXT NOT NULL,
  tab_order INTEGER NOT NULL,
  is_active INTEGER NOT NULL DEFAULT 0,
  -- Set only by the user; until then a tab is called what its paper is.
  name TEXT,
  -- Where the paper was left, y from the top of the page. Both or none.
  place_page INTEGER,
  place_y REAL
);
INSERT INTO "project_tabs" VALUES('b09a0caf-1eed-48f9-ab0c-f51a6edf2a8b','73c55bb7-d7d6-4b1f-bae0-c1b6aec67978','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',0,1,NULL,1,120.0);
CREATE TABLE project_tags (
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
  PRIMARY KEY (project_id, tag_id)
);
INSERT INTO "project_tags" VALUES('73c55bb7-d7d6-4b1f-bae0-c1b6aec67978','74a59529-95d5-46e1-a2ca-b9677e465a38');
CREATE TABLE projects (
  id TEXT PRIMARY KEY,
  root_paper_key TEXT NOT NULL,
  -- Set only by the user; until then a project is called what its root paper is.
  name TEXT,
  status TEXT NOT NULL CHECK (status IN ('planned', 'reading', 'done')),
  opened_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
INSERT INTO "projects" VALUES('73c55bb7-d7d6-4b1f-bae0-c1b6aec67978','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983','A project','done','2026-12-31T02:47:37.112067709Z','2026-12-31T02:47:37.090667802Z','2026-12-31T02:47:37.133154142Z');
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT INTO "settings" VALUES('note_font_pt','12');
CREATE TABLE sticky_notes (
  id TEXT PRIMARY KEY,
  paper_key TEXT NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  w REAL NOT NULL,
  h REAL NOT NULL,
  title TEXT NOT NULL,
  color_id TEXT NOT NULL CHECK (color_id IN ('H1', 'H2', 'H3', 'H4', 'H5')),
  body TEXT NOT NULL DEFAULT '',
  visible INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
INSERT INTO "sticky_notes" VALUES('0f56ca5b-2ed2-4e70-b453-386bdec9ad28','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',300.0,90.0,180.0,120.0,'A note','H3','Its text',1,'2026-12-31T02:47:37.200228702Z','2026-12-31T02:47:37.213673611Z');
CREATE TABLE tags (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL
);
INSERT INTO "tags" VALUES('74a59529-95d5-46e1-a2ca-b9677e465a38','A tag','2026-12-31T02:47:37.143112557Z');
CREATE TABLE text_boxes (
  id TEXT PRIMARY KEY,
  paper_key TEXT NOT NULL,
  page INTEGER NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  w REAL NOT NULL,
  h REAL NOT NULL,
  text TEXT NOT NULL,
  size_pt REAL NOT NULL,
  -- #rrggbb, NULL is black.
  color TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
INSERT INTO "text_boxes" VALUES('df71d20c-ff46-4947-a070-ed511b5c5cb2','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',1,72.0,300.0,120.0,20.0,'Black text',11.0,NULL,'2026-12-31T02:47:37.223509917Z','2026-12-31T02:47:37.223520261Z');
INSERT INTO "text_boxes" VALUES('245d642d-a703-465c-96af-ed2be77cebfa','local-1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',1,72.0,300.0,120.0,20.0,'Red text',11.0,'#ff0000','2026-12-31T02:47:37.233157907Z','2026-12-31T02:47:37.233168971Z');
CREATE TABLE texts (
  -- The sha256 of the PDF, or the key of a paper that has none kept.
  file TEXT PRIMARY KEY,
  reader INTEGER NOT NULL,
  -- One string for each page, with a printed line in each line.
  pages TEXT NOT NULL
);
INSERT INTO "texts" VALUES('1815a23ef0edde31981cb725da0ba0342c5c4d0bf52dc8d766023a501ae8c983',1,'["Line 1 of page 1 of a paper for a trial of the app.\nLine 2 of page 1 of a paper for a trial of the app.\nLine 3 of page 1 of a paper for a trial of the app.\nLine 4 of page 1 of a paper for a trial of the app.\nLine 5 of page 1 of a paper for a trial of the app.\nLine 6 of page 1 of a paper for a trial of the app.\nLine 7 of page 1 of a paper for a trial of the app.\nLine 8 of page 1 of a paper for a trial of the app.\nLine 9 of page 1 of a paper for a trial of the app.\nLine 10 of page 1 of a paper for a trial of the app.\nLine 11 of page 1 of a paper for a trial of the app.\nLine 12 of page 1 of a paper for a trial of the app.\nLine 13 of page 1 of a paper for a trial of the app.\nLine 14 of page 1 of a paper for a trial of the app.\nLine 15 of page 1 of a paper for a trial of the app.\nLine 16 of page 1 of a paper for a trial of the app.\nLine 17 of page 1 of a paper for a trial of the app.\nLine 18 of page 1 of a paper for a trial of the app.\nLine 19 of page 1 of a paper for a trial of the app.\nLine 20 of page 1 of a paper for a trial of the app.\nLine 21 of page 1 of a paper for a trial of the app.\nLine 22 of page 1 of a paper for a trial of the app.\nLine 23 of page 1 of a paper for a trial of the app.\nLine 24 of page 1 of a paper for a trial of the app.\nLine 25 of page 1 of a paper for a trial of the app.\nLine 26 of page 1 of a paper for a trial of the app.\nLine 27 of page 1 of a paper for a trial of the app.\nLine 28 of page 1 of a paper for a trial of the app.\nLine 29 of page 1 of a paper for a trial of the app.\nLine 30 of page 1 of a paper for a trial of the app.\nLine 31 of page 1 of a paper for a trial of the app.\nLine 32 of page 1 of a paper for a trial of the app.\nLine 33 of page 1 of a paper for a trial of the app.\nLine 34 of page 1 of a paper for a trial of the app.\nLine 35 of page 1 of a paper for a trial of the app.\nLine 36 of page 1 of a paper for a trial of the app.\nLine 37 of page 1 of a paper for a trial of the app.\nLine 38 of page 1 of a paper for a trial of the app.\nLine 39 of page 1 of a paper for a trial of the app.\nLine 40 of page 1 of a paper for a trial of the app.","Line 1 of page 2 of a paper for a trial of the app.\nLine 2 of page 2 of a paper for a trial of the app.\nLine 3 of page 2 of a paper for a trial of the app.\nLine 4 of page 2 of a paper for a trial of the app.\nLine 5 of page 2 of a paper for a trial of the app.\nLine 6 of page 2 of a paper for a trial of the app.\nLine 7 of page 2 of a paper for a trial of the app.\nLine 8 of page 2 of a paper for a trial of the app.\nLine 9 of page 2 of a paper for a trial of the app.\nLine 10 of page 2 of a paper for a trial of the app.\nLine 11 of page 2 of a paper for a trial of the app.\nLine 12 of page 2 of a paper for a trial of the app.\nLine 13 of page 2 of a paper for a trial of the app.\nLine 14 of page 2 of a paper for a trial of the app.\nLine 15 of page 2 of a paper for a trial of the app.\nLine 16 of page 2 of a paper for a trial of the app.\nLine 17 of page 2 of a paper for a trial of the app.\nLine 18 of page 2 of a paper for a trial of the app.\nLine 19 of page 2 of a paper for a trial of the app.\nLine 20 of page 2 of a paper for a trial of the app.\nLine 21 of page 2 of a paper for a trial of the app.\nLine 22 of page 2 of a paper for a trial of the app.\nLine 23 of page 2 of a paper for a trial of the app.\nLine 24 of page 2 of a paper for a trial of the app.\nLine 25 of page 2 of a paper for a trial of the app.\nLine 26 of page 2 of a paper for a trial of the app.\nLine 27 of page 2 of a paper for a trial of the app.\nLine 28 of page 2 of a paper for a trial of the app.\nLine 29 of page 2 of a paper for a trial of the app.\nLine 30 of page 2 of a paper for a trial of the app.\nLine 31 of page 2 of a paper for a trial of the app.\nLine 32 of page 2 of a paper for a trial of the app.\nLine 33 of page 2 of a paper for a trial of the app.\nLine 34 of page 2 of a paper for a trial of the app.\nLine 35 of page 2 of a paper for a trial of the app.\nLine 36 of page 2 of a paper for a trial of the app.\nLine 37 of page 2 of a paper for a trial of the app.\nLine 38 of page 2 of a paper for a trial of the app.\nLine 39 of page 2 of a paper for a trial of the app.\nLine 40 of page 2 of a paper for a trial of the app."]');
CREATE INDEX idx_project_tabs_project ON project_tabs (project_id);
CREATE INDEX idx_project_references_project_paper ON project_references (project_id, paper_key);
CREATE INDEX idx_highlights_paper ON highlights (paper_key);
CREATE INDEX idx_figure_edits_paper ON figure_edits (paper_key);
CREATE INDEX idx_sticky_notes_paper ON sticky_notes (paper_key);
CREATE INDEX idx_text_boxes_paper ON text_boxes (paper_key);
CREATE INDEX idx_captures_project_paper ON captures (project_id, paper_key);
COMMIT;
PRAGMA user_version = 23;
