-- Personal data and projects, plus caches that can be rebuilt.
-- Paper keys are either an OpenAlex Work ID (W123) or a provisional local-<sha256>.
-- Geometry is PDF points. Timestamps are RFC 3339 UTC.

CREATE TABLE tags (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  created_at TEXT NOT NULL
);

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

CREATE TABLE project_tags (
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
  PRIMARY KEY (project_id, tag_id)
);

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
CREATE INDEX idx_project_tabs_project ON project_tabs (project_id);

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
CREATE INDEX idx_project_references_project_paper ON project_references (project_id, paper_key);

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
CREATE INDEX idx_highlights_paper ON highlights (paper_key);

-- What the user made of the regions of images that were read from a PDF.
CREATE TABLE figure_edits (
  id TEXT PRIMARY KEY,
  paper_key TEXT NOT NULL,
  page INTEGER NOT NULL,
  -- Each a box in JSON: as it was read, NULL for a new one, and as it is now, NULL when it is none.
  original TEXT,
  rect TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX idx_figure_edits_paper ON figure_edits (paper_key);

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
CREATE INDEX idx_sticky_notes_paper ON sticky_notes (paper_key);

CREATE TABLE text_boxes (
  id TEXT PRIMARY KEY,
  paper_key TEXT NOT NULL,
  page INTEGER NOT NULL,
  x REAL NOT NULL,
  y REAL NOT NULL,
  w REAL NOT NULL,
  h REAL NOT NULL,
  text TEXT NOT NULL,
  -- The text is LaTeX.
  is_formula INTEGER NOT NULL DEFAULT 0,
  size_pt REAL NOT NULL,
  -- #rrggbb, NULL is black.
  color TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX idx_text_boxes_paper ON text_boxes (paper_key);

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
CREATE INDEX idx_captures_project_paper ON captures (project_id, paper_key);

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

-- What is printed in the PDFs, for searching.
CREATE TABLE texts (
  -- The sha256 of the PDF, or the key of a paper that has none kept.
  file TEXT PRIMARY KEY,
  reader INTEGER NOT NULL,
  -- One string for each page, with a printed line in each line.
  pages TEXT NOT NULL
);

-- What was read from the pictures of pages that have no letters in their PDF, or whose letters the
-- user does not want.
CREATE TABLE ocr_pages (
  -- As in `texts`.
  file TEXT NOT NULL,
  page INTEGER NOT NULL,
  -- Empty for a page with letters that is still to be read.
  model TEXT NOT NULL,
  -- A JSON list of the lines in the order of reading: the corners in points, clockwise from where
  -- the text begins, and each letter with where it begins and ends in the line, from 0 to 1, and
  -- how sure the model was of it. Then the words that the correction reads in another way.
  lines TEXT NOT NULL,
  read_at TEXT NOT NULL,
  -- Whether it stands for letters that the PDF has.
  is_instead INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (file, page)
);

-- What was found in the pictures of the pages. A page without a row was not looked at.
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

-- What the passages of the pages mean. A page without a row was not read for it.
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

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE openalex_works (
  openalex_id TEXT PRIMARY KEY,
  payload TEXT NOT NULL,
  fetched_at TEXT NOT NULL
);

CREATE TABLE graph_cache (
  root_paper_key TEXT PRIMARY KEY,
  nodes TEXT NOT NULL,
  edges TEXT NOT NULL,
  computed_at TEXT NOT NULL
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

-- What Semantic Scholar said together with the list of another paper, until the paper is asked for.
CREATE TABLE semantic_scholar_lists (
  -- The id Semantic Scholar was asked with.
  paper TEXT PRIMARY KEY,
  cited TEXT NOT NULL
);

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

CREATE TABLE openalex_ledger (
  day TEXT PRIMARY KEY,
  credits_spent INTEGER NOT NULL DEFAULT 0,
  usd_spent REAL NOT NULL DEFAULT 0,
  requests INTEGER NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL
);

-- What the authors of a paper on arXiv name in its abstract or its comment. A row without either was asked for too.
CREATE TABLE paper_links (
  arxiv_id TEXT PRIMARY KEY,
  repository TEXT,
  site TEXT,
  asked_at TEXT NOT NULL
);

CREATE TABLE papers_in_notion (
  paper_key TEXT PRIMARY KEY,
  -- Null while the paper waits to be brought there.
  page_id TEXT,
  -- Of the PDF that is there, empty without one.
  sha256 TEXT NOT NULL DEFAULT '',
  -- What was written into the other columns, as JSON.
  properties TEXT NOT NULL DEFAULT ''
);

-- Larger than one file may be in the workspace.
CREATE TABLE papers_refused (
  paper_key TEXT PRIMARY KEY,
  bytes INTEGER NOT NULL,
  is_told INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE paper_openings (
  paper_key TEXT PRIMARY KEY,
  times INTEGER NOT NULL,
  opened_at TEXT NOT NULL
);

CREATE TABLE api_uses (
  -- The id of an API of the user.
  api TEXT NOT NULL,
  -- Empty for a service that only translates.
  model TEXT NOT NULL,
  task TEXT NOT NULL,
  day TEXT NOT NULL,
  requests INTEGER NOT NULL,
  -- Null while no answer has told them.
  input_tokens INTEGER,
  output_tokens INTEGER,
  characters INTEGER,
  PRIMARY KEY (api, model, task, day)
);
