use crate::db::{RecipeRow, UserRow};
use crate::models::{AuthorInfo, Comment, RecipeDetail};
use maud::{html, Markup, PreEscaped};

const CSS: &str = r#"
@font-face {
  font-family: "Fraunces";
  src: url("/fonts/fraunces.woff2") format("woff2");
  font-weight: 100 900;
  font-display: swap;
}
@font-face {
  font-family: "Source Sans 3";
  src: url("/fonts/source-sans-3.woff2") format("woff2");
  font-weight: 200 900;
  font-display: swap;
}

/* CSS Custom Properties for Light/Dark Themes */
:root {
  --font-title: "Fraunces", Georgia, serif;
  --font-body: "Source Sans 3", system-ui, sans-serif;

  /* Light theme (enhanced contrast) - WCAG AAA compliant */
  --color-text-primary: #0a0a0a;      /* was #222 - 15.8:1 contrast */
  --color-text-secondary: #2d2d2d;    /* was #666 - 8.3:1 contrast */
  --color-text-meta: #404040;         /* was #999 - 7.1:1 contrast */
  --color-text-placeholder: #505050;  /* was #999 - improved */
  --color-background: #ffffff;
  --color-surface: #f8f8f8;           /* was #f9f9f9 */
  --color-surface-alt: #f0f0f0;       /* was #f5f5f5 */
  --color-border: #d0d0d0;            /* was #ccc */
  --color-border-subtle: #e5e5e5;     /* was #eee */
  --color-border-light: #f0f0f0;      /* was #ddd */
  --color-accent: #5a7d5a;            /* sage green */
  --color-accent-hover: #4a6d4a;
  --color-accent-text: #ffffff;
  --color-error: #8b0000;             /* was #b44 - 7.2:1 contrast */
  --color-ingredient: #1c6e2a;
  --color-ingredient-bg: #eaf4ea;
  --color-equipment: #7d4d5d;
  --color-equipment-bg: #f5eef2;
  --color-timer: #2b5c8f;
  --color-timer-bg: #e8f0ff;         /* was #eef - cleaner */
  --color-code-bg: #eeeeee;          /* was #f0f0f0 */
}

[data-theme="dark"] {
  color-scheme: dark; /* native checkboxes, inputs and scrollbars */
  /* Dark theme - WCAG AAA compliant */
  --color-text-primary: #f8f8f8;      /* 15.5:1 contrast */
  --color-text-secondary: #d0d0d0;    /* 8.5:1 contrast */
  --color-text-meta: #b0b0b0;         /* 6.8:1 contrast */
  --color-text-placeholder: #909090;  /* 4.7:1 contrast */
  --color-background: #0a0a0a;
  --color-surface: #151515;
  --color-surface-alt: #1a1a1a;
  --color-border: #333333;
  --color-border-subtle: #2a2a2a;
  --color-border-light: #404040;
  --color-accent: #7bb37b;            /* lighter sage for dark bg */
  --color-accent-hover: #8bc88b;
  --color-accent-text: #0a0a0a;
  --color-error: #ff6b6b;             /* 4.8:1 contrast */
  --color-ingredient: #55cc66;        /* bright green for dark bg */
  --color-ingredient-bg: #162516;
  --color-equipment: #cc88aa;         /* bright purple for dark bg */
  --color-equipment-bg: #251622;
  --color-timer: #66aadd;            /* bright blue for dark bg */
  --color-timer-bg: #1a2a3a;         /* dark blue bg */
  --color-code-bg: #1a1a1a;          /* dark code background */
}

*, *::before, *::after {
  box-sizing: border-box;
}

body {
  font-family: var(--font-body);
  font-size: 18px;
  line-height: 1.55;
  color: var(--color-text-primary);
  background: var(--color-background);
  max-width: 640px; /* 600px plus padding */
  margin: 0 auto;
  padding: 20px;
}

button, input {
  font-family: inherit;
}

a { 
  color: var(--color-accent); 
  text-decoration: none; 
}
a:hover { 
  text-decoration: underline; 
}

header { 
  margin-bottom: 30px; 
  display: flex; 
  justify-content: space-between; 
  align-items: baseline; 
}
.logo { 
  font-weight: 600; 
  font-size: 18px; 
  color: var(--color-text-primary); 
  text-decoration: none; 
}
.logo:hover { 
  text-decoration: none; 
}

/* Home page */
.welcome-card.home {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  margin-bottom: 36px;
}
/* Recipe names flick past here before "Surprise me" opens one */
.greeting {
  flex: 1 1 auto;
  min-width: 0;
}
.flicking {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.home-actions {
  display: flex;
  gap: 10px;
}
.home-btn {
  padding: 6px 12px;
  background: var(--color-accent);
  color: var(--color-accent-text);
  border: 1px solid var(--color-accent);
  border-radius: 4px;
  font-size: 16px;
  line-height: 1.4;
  cursor: pointer;
}
.home-btn:hover {
  background: var(--color-accent-hover);
  text-decoration: none;
}
.home-btn.secondary {
  background: var(--color-background);
  color: var(--color-text-primary);
  border-color: var(--color-border);
}
.home-btn.secondary:hover {
  background: var(--color-surface-alt);
}
.more-languages {
  padding-top: 18px;
  border-top: 1px solid var(--color-border-subtle);
}
.more-languages button {
  font-family: inherit;
  color: var(--color-accent);
}
.more-languages button:hover {
  color: var(--color-accent-hover);
}
.language-settings {
  display: flex;
  flex-wrap: wrap;
  gap: 10px 24px;
}
.language-settings label {
  display: flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
}
.language-settings input {
  width: 18px;
  height: 18px;
  margin: 0;
  accent-color: var(--color-accent);
}
.language-line {
  margin: 20px 0 0;
}
.language-line select {
  field-sizing: content;
  appearance: none;
  padding: 0;
  border: none;
  border-bottom: 1.5px dotted var(--color-accent);
  border-radius: 0;
  background: none;
  font: inherit;
  color: var(--color-accent);
  cursor: pointer;
}
.language-line option {
  background: var(--color-background);
  color: var(--color-text-primary);
}
.recipe-rows {
  margin: 0;
  padding: 0;
  list-style: none;
}
.recipe-row {
  position: relative;
  margin: 0 0 40px;
}
/* The bullet hangs in the page margin, so the text keeps its left edge */
.recipe-row::before {
  content: "";
  position: absolute;
  top: 14px;
  left: -14px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--color-accent);
}
.recipe-row-title {
  font-family: var(--font-title);
  font-size: 30px;
  font-weight: 600;
  letter-spacing: -0.015em;
  line-height: 1.1;
  color: var(--color-text-primary);
}
/* The whole block opens the recipe, except the author link */
.recipe-row-title::after {
  content: "";
  position: absolute;
  inset: 0;
}
.recipe-excerpt {
  margin: 8px 0;
  line-height: 1.65;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.time-line {
  display: flex;
  height: 3px;
  margin: 12px 0 6px;
}
.time-line .prep {
  background: var(--color-text-primary);
}
.time-line .cook {
  background: var(--color-timer);
  opacity: 0.45;
}
.recipe-row-meta {
  font-size: 15px;
  color: var(--color-text-meta);
}
.recipe-row-meta a {
  position: relative;
  z-index: 1;
  color: inherit;
}

/* Lists */
.list-banner {
  margin-bottom: 36px;
  padding: 24px 20px;
  background: var(--color-surface);
  border: 1px solid var(--color-border-subtle);
  border-radius: 4px;
}
.list-banner .meta {
  margin: 8px 0 0;
}
.list-banner h1 {
  margin: 0;
  overflow-wrap: anywhere;
}
.list-banner p {
  margin: 10px 0;
  white-space: pre-line;
}
.list-banner .home-actions {
  margin-top: 18px;
}
.delete-list {
  margin-top: 40px;
  font-size: 15px;
  color: var(--color-text-meta);
}
.meta .list-button {
  font-family: inherit;
  color: var(--color-accent);
}
.meta .list-button:hover {
  color: var(--color-accent-hover);
}
.list-sheet {
  width: min(400px, calc(100% - 32px));
  padding: 0;
  border: 1px solid var(--color-border-subtle);
  border-radius: 12px;
  background: var(--color-background);
  color: var(--color-text-primary);
  font-size: 18px;
}
.list-sheet::backdrop {
  background: rgba(0, 0, 0, 0.45);
}
.list-sheet form {
  padding: 24px;
}
.list-sheet h2 {
  margin: 0 0 12px;
}
.list-sheet-lists {
  max-height: 45vh;
  overflow-y: auto;
  /* Room for the focus outline, which scrolling would cut off */
  margin: 0 -4px;
  padding: 0 4px;
}
.list-sheet label {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 11px 0;
  border-bottom: 1px solid var(--color-border-subtle);
  cursor: pointer;
}
.list-sheet input[type="checkbox"] {
  width: 20px;
  height: 20px;
  margin: 0;
  flex: none;
  accent-color: var(--color-accent);
}
.list-sheet-name {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}
.list-sheet .count {
  font-size: 15px;
  color: var(--color-text-meta);
}
.list-sheet input[type="text"] {
  width: 100%;
  padding: 13px 0;
  border: none;
  border-bottom: 1px solid var(--color-border-subtle);
  border-radius: 0;
  outline: none;
  font: inherit;
  background: none;
  color: inherit;
}
.list-sheet input[type="text"]:focus {
  border-bottom-color: var(--color-accent);
}
.list-sheet-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-top: 20px;
}
/* On phones it slides in from the bottom, within reach of a thumb */
@media (max-width: 600px) {
  .list-sheet {
    width: 100%;
    max-width: 100%;
    margin: auto 0 0;
    border-width: 1px 0 0;
    border-radius: 16px 16px 0 0;
  }
  .list-sheet[open] {
    animation: sheet-in 0.2s ease-out;
  }
}
@keyframes sheet-in {
  from { transform: translateY(100%); }
}

/* Profile */
.profile-header {
  display: flex;
  align-items: center;
  gap: 16px;
}
.profile-header img {
  width: 72px;
  height: 72px;
  border-radius: 50%;
  object-fit: cover;
}
.profile-header h1, .profile-header .meta {
  margin: 0;
}
.profile-bio {
  white-space: pre-line;
}
.profile-list {
  margin: 0;
  padding: 0;
  list-style: none;
}
.profile-list li {
  display: flex;
  justify-content: space-between;
  align-items: baseline;
  gap: 16px;
  margin: 0;
  padding: 12px 0;
  border-top: 1px solid var(--color-border-subtle);
}
.profile-list li > a {
  color: var(--color-text-primary);
}
.profile-list-meta {
  display: flex;
  flex: none;
  gap: 14px;
  font-size: 15px;
  color: var(--color-text-meta);
}
.profile-list-meta a {
  color: inherit;
}

.list-row a {
  flex: 1;
  min-width: 0;
}
.list-row-name {
  display: block;
  font-family: var(--font-title);
  font-size: 21px;
  font-weight: 600;
  line-height: 1.3;
}
.list-row-preview {
  display: block;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 15px;
  color: var(--color-text-meta);
}

.link-button {
  background: none;
  border: none;
  padding: 0;
  font-size: inherit;
  color: inherit;
  cursor: pointer;
}
.link-button:hover {
  color: var(--color-error);
  text-decoration: underline;
}
.profile-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 16px;
}

h1 {
  font-family: var(--font-title);
  font-size: 34px;
  font-weight: 600;
  letter-spacing: -0.01em;
  margin: 24px 0 8px;
  line-height: 1.12;
}
.meta {
  font-size: 15px;
  color: var(--color-text-meta);
  margin-bottom: 14px;
}
.description {
  margin-bottom: 14px;
  color: var(--color-text-secondary);
}
.recipe-info-bar {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 24px;
  margin-bottom: 28px;
  font-size: 15px;
}
.recipe-info-item {
  color: var(--color-text-meta);
  white-space: nowrap;
}
.recipe-info-item strong {
  color: var(--color-text-primary);
  font-weight: 600;
}

h2 {
  font-family: var(--font-title);
  font-size: 22px;
  font-weight: 600;
  letter-spacing: -0.01em;
  margin: 32px 0 14px;
  line-height: 1.3;
}
ul, ol {
  margin-left: 20px;
}
li {
  margin-bottom: 8px;
}

.comments {
  margin-top: 40px;
  border-top: 1px solid var(--color-border-subtle);
  padding-top: 20px;
}

/* A title with a small control at the end of the same line */
.section-header {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: baseline;
  margin: 32px 0 14px;
}
.section-header h2 {
  margin: 0;
}
.section-header .count {
  font: 400 15px var(--font-body);
  color: var(--color-text-meta);
  letter-spacing: 0;
  margin-left: 4px;
}

/* Ingredients look the same here as in the steps */
.ingredient-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin: 0;
  padding: 0;
  list-style: none;
}
.ingredient-tags li {
  margin: 0;
}
.ingredient-tags button {
  background: var(--color-ingredient-bg);
  color: var(--color-ingredient);
  font-size: 16px;
  font-weight: 500;
  line-height: 1.3;
  text-align: left;
  padding: 5px 9px;
  border: none;
  border-radius: 4px;
  cursor: pointer;
}
.ingredient-tags .equipment {
  color: var(--color-equipment);
  background: var(--color-equipment-bg);
}
.ingredient-tags .amount {
  color: var(--color-text-secondary);
  font-weight: normal;
}
.ingredient-tags [aria-pressed="true"] {
  background: var(--color-surface-alt);
  text-decoration: line-through;
  animation: pop 0.25s ease-out;
}
.ingredient-tags [aria-pressed="true"],
.ingredient-tags [aria-pressed="true"] .amount {
  color: var(--color-text-meta);
}
@keyframes pop {
  40% { transform: scale(1.1); }
}
.all-gathered {
  margin: 0;
  color: var(--color-text-meta);
}
.all-gathered:not(:empty) {
  margin-top: 12px;
}

.keep-awake {
  font-size: 15px;
  color: var(--color-text-meta);
  cursor: pointer;
}
.keep-awake input {
  margin: 0 4px 0 0;
  vertical-align: -1px;
  accent-color: var(--color-accent);
}

#recipe-content h3 {
  font-size: 18px;
  font-weight: 600;
  margin: 28px 0 12px;
}
#recipe-content p {
  margin: 0 0 16px;
}
#recipe-content .step {
  display: grid;
  grid-template-columns: 20px 1fr;
  gap: 12px;
  align-items: baseline;
}
.step-number {
  font-family: var(--font-title);
  font-weight: 600;
  color: var(--color-accent);
}
#recipe-content .ingredient,
#recipe-content .equipment,
.recipe-excerpt span {
  font-size: inherit;
  padding: 1px 5px;
  border-radius: 4px;
  -webkit-box-decoration-break: clone;
  box-decoration-break: clone;
}
/* Only timers can be tapped, so only they get an outline */
#recipe-content .timer {
  font: inherit;
  font-size: 17px;
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  padding: 2px 10px;
  border: 1px solid currentColor;
  border-radius: 14px;
}

.recipe-image {
  width: 100%;
  aspect-ratio: 4 / 3;
  object-fit: cover;
  display: block;
  border-radius: 8px;
}
@media (max-width: 640px) {
  .recipe-image {
    width: calc(100% + 40px);
    margin: 0 -20px;
    border-radius: 0;
  }
}

.comment { 
  margin-bottom: 15px; 
}
.comment-meta { 
  font-size: 13px; 
  color: var(--color-text-secondary); 
}
.comment-text { 
  margin-top: 3px; 
}
.comment-children { 
  margin-left: 25px; 
  margin-top: 10px; 
}

.login-form { 
  max-width: 300px; 
}
.login-form input { 
  width: 100%; 
  padding: 8px; 
  margin-bottom: 10px; 
  border: 1px solid var(--color-border); 
  border-radius: 4px; 
  background: var(--color-background);
  color: var(--color-text-primary);
}
.login-form button { 
  padding: 8px 16px; 
  background: var(--color-accent); 
  color: var(--color-accent-text); 
  border: none; 
  border-radius: 4px; 
  cursor: pointer; 
}
.login-form button:hover { 
  background: var(--color-accent-hover); 
}
.error { 
  color: var(--color-error); 
  margin-bottom: 10px; 
}
.user-info { 
  font-size: 14px; 
  color: var(--color-text-secondary); 
}

dl { 
  margin: 0; 
}
dt { 
  font-weight: 600; 
  margin-top: 15px; 
}
dd { 
  margin: 5px 0 0 0; 
  color: var(--color-text-secondary); 
}
.nav-links { 
  display: flex; 
  gap: 15px; 
}

/* Recipe Form Styles */
.recipe-form { 
  margin-top: 20px; 
}
.form-group { 
  margin-bottom: 20px; 
}
.form-group label { 
  display: block; 
  font-weight: 600; 
  margin-bottom: 5px; 
}
.form-group input,
.form-group textarea {
  width: 100%;
  padding: 8px;
  border: 1px solid var(--color-border);
  border-radius: 4px;
  font-family: inherit;
  font-size: 16px; /* iPhones zoom in on anything smaller */
  background: var(--color-background);
  color: var(--color-text-primary);
}
.form-group textarea {
  resize: vertical;
}
.form-row { 
  display: flex; 
  gap: 20px; 
}
.form-row .form-group { 
  flex: 1; 
}
.form-row .form-group input { 
  width: 100%; 
}
.help-text { 
  font-size: 13px; 
  color: var(--color-text-secondary); 
  margin-top: 5px; 
}
.help-text code { 
  background: var(--color-code-bg); 
  padding: 2px 4px; 
  border-radius: 3px; 
  font-size: 12px; 
}

.form-note {
  font-weight: normal;
  font-size: 13px;
  color: var(--color-text-meta);
}

.parse-box {
  margin-bottom: 24px;
  padding: 16px;
  border: 1px dashed var(--color-border);
  border-radius: 8px;
  background: var(--color-bg-subtle, rgba(0,0,0,0.02));
}

/* The label is the button; the input stays reachable by keyboard */
.parse-box input[type="file"] {
  position: absolute;
  opacity: 0;
  width: 1px;
}
.parse-box input[type="file"]:focus-visible + label {
  outline: 2px solid var(--color-accent);
  outline-offset: 2px;
}
.parse-box label {
  display: inline-block;
}
.parse-box p {
  margin: 0 0 12px;
}

.parse-link {
  display: flex;
  gap: 8px;
  margin-top: 12px;
}
.parse-link input {
  flex: 1;
  min-width: 0;
  padding: 6px 8px;
  border: 1px solid var(--color-border);
  border-radius: 4px;
  font-family: inherit;
  font-size: 16px; /* iPhones zoom in on anything smaller */
  background: var(--color-background);
  color: var(--color-text-primary);
}
.parse-link button {
  flex: none;
  font-family: inherit;
}

.parse-status {
  display: block;
  margin-top: 8px;
  font-size: 13px;
}

.parse-status.loading { color: var(--color-text-meta); }
.parse-status.success { color: var(--color-success, #2e7d32); }
.parse-status.error { color: var(--color-error, #c62828); }

.image-preview[hidden], .remove-image-btn[hidden] {
  display: none !important;
}
.image-preview {
  margin-bottom: 8px;
  position: relative;
  display: inline-block;
}

.image-preview img {
  max-width: 200px;
  max-height: 200px;
  border-radius: 8px;
  border: 1px solid var(--color-border);
}

.remove-image-btn {
  position: absolute;
  top: -8px;
  right: -8px;
  background: var(--color-error);
  color: white;
  border: none;
  border-radius: 50%;
  width: 24px;
  height: 24px;
  cursor: pointer;
  font-size: 12px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.remove-image-btn:hover {
  background: #a00000;
}

.form-actions { 
  display: flex; 
  gap: 15px; 
  align-items: center; 
  margin-top: 25px; 
}
.btn-primary { 
  padding: 10px 20px; 
  background: var(--color-accent); 
  color: var(--color-accent-text); 
  border: none; 
  border-radius: 4px; 
  cursor: pointer; 
  font-size: 15px; 
}
.btn-primary:hover { 
  background: var(--color-accent-hover); 
}
.btn-secondary { 
  padding: 10px 20px; 
  color: var(--color-text-secondary); 
  text-decoration: none; 
}
.btn-secondary:hover { 
  color: var(--color-text-primary); 
}

.preview-section { 
  margin-top: 30px; 
  padding: 20px; 
  background: var(--color-surface); 
  border-radius: 8px; 
  border: 1px solid var(--color-border-subtle); 
}
.preview-section h2 { 
  margin-top: 0; 
}
.preview-content { 
  line-height: 1.7; 
}
.preview-content p { 
  margin: 0 0 10px 0; 
}
.preview-placeholder { 
  color: var(--color-text-placeholder); 
  font-style: italic; 
}
.preview-ingredients { 
  margin-top: 20px; 
  padding-top: 20px; 
  border-top: 1px solid var(--color-border-light); 
}
.preview-ingredients h3 { 
  font-size: 14px; 
  font-weight: 600; 
  margin: 15px 0 8px; 
  color: var(--color-text-primary); 
}
.preview-ingredients ul { 
  margin: 0 0 15px 20px; 
}
.preview-ingredients li { 
  margin-bottom: 4px; 
}

.ingredient {
  color: var(--color-ingredient);
  background: var(--color-ingredient-bg);
  font-weight: 500;
  padding: 2px 6px;
  border-radius: 3px;
  font-size: 14px;
}
.ingredient .amount { 
  color: var(--color-text-secondary); 
  font-weight: normal; 
}
.equipment {
  color: var(--color-equipment);
  background: var(--color-equipment-bg);
  font-weight: 500;
  padding: 2px 6px;
  border-radius: 3px;
  font-size: 14px;
}
.timer {
  color: var(--color-timer);
  background: var(--color-timer-bg);
  padding: 2px 6px;
  border-radius: 3px;
  font-size: 14px;
  white-space: nowrap;
}
.timer[data-seconds] { cursor: pointer; }
.timer[data-seconds]:hover { filter: brightness(0.9); }
/* Fills up from the left as the time passes */
.timer.timer-running {
  outline: 2px solid var(--color-timer);
  background-image: linear-gradient(color-mix(in srgb, var(--color-timer) 22%, transparent) 0 0);
  background-repeat: no-repeat;
  background-size: var(--elapsed, 0%) 100%;
}
.timer.timer-ending { animation: simmer 0.3s ease-in-out infinite; }
@keyframes simmer {
  25% { transform: rotate(-2deg); }
  75% { transform: rotate(2deg); }
}
.timer.timer-done { background: #d4edda; color: #155724; outline: none; }


/* Tab-based recipe editor */
.editor-tabs {
  display: flex;
  border-bottom: 1px solid var(--color-border-light);
  margin-bottom: 0;
  gap: 5px;
}
.editor-tab {
  padding: 8px 16px;
  background: var(--color-surface-alt);
  border: 1px solid var(--color-border-light);
  border-bottom: none;
  border-radius: 4px 4px 0 0;
  cursor: pointer;
  font-size: 14px;
  color: var(--color-text-secondary);
}
.editor-tab:hover {
  background: var(--color-border-subtle);
}
.editor-tab.active {
  background: var(--color-background);
  color: var(--color-text-primary);
  margin-bottom: -1px;
}
.editor-panel {
  display: none;
  border: 1px solid var(--color-border-light);
  border-top: none;
  border-radius: 0 0 4px 4px;
  padding: 15px;
  background: var(--color-background);
}
.editor-panel.active {
  display: block;
}
.editor-panel textarea {
  margin: 0;
  border: none;
  padding: 0;
  min-height: 300px;
  font-family: ui-monospace, monospace;
  line-height: 1.5;
  background: var(--color-background);
  color: var(--color-text-primary);
}
.editor-panel .preview-content {
  min-height: 300px;
}
.editor-panel .preview-section {
  margin-top: 0;
  border: none;
  background: none;
  padding: 0;
}

/* Theme toggle */
.theme-toggle {
  background: none;
  border: none;
  cursor: pointer;
  font-size: 15px;
  padding: 0;
  color: var(--color-text-secondary);
  line-height: 1;
  opacity: 0.6;
}
.theme-toggle:hover {
  opacity: 1;
}

/* Welcome card styles */
.welcome-card {
  background: var(--color-surface);
  padding: 15px;
  margin-bottom: 25px;
  border-radius: 4px;
  border: 1px solid var(--color-border-subtle);
}

@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation: none !important;
  }
}
"#;

pub fn base_layout(title: &str, content: Markup) -> Markup {
    base_layout_with_user(title, content, None)
}

pub fn base_layout_with_user(title: &str, content: Markup, user_handle: Option<&str>) -> Markup {
    base_layout_with_user_and_class(title, content, user_handle, None)
}

pub fn base_layout_with_user_and_class(
    title: &str,
    content: Markup,
    user_handle: Option<&str>,
    body_class: Option<&str>,
) -> Markup {
    html! {
        (maud::DOCTYPE)
        html lang="en" {
            head {
                meta charset="UTF-8";
                meta name="viewport" content="width=device-width, initial-scale=1.0";
                title { (title) }
                link rel="icon" href="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'><text y='.9em' font-size='90'>🧑‍🍳</text></svg>";
                link rel="preload" href="/fonts/fraunces.woff2" as="font" type="font/woff2" crossorigin;
                link rel="preload" href="/fonts/source-sans-3.woff2" as="font" type="font/woff2" crossorigin;
                style { (PreEscaped(CSS)) }
                script {
                    (PreEscaped(r#"
(function() {
  function getStoredTheme() {
    try {
      return localStorage.getItem('theme');
    } catch (e) {
      return null;
    }
  }
  
  function getSystemTheme() {
    return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  
  function getCurrentTheme() {
    const stored = getStoredTheme();
    return stored || getSystemTheme();
  }
  
  function applyTheme(theme) {
    document.documentElement.setAttribute('data-theme', theme);
  }
  
  function setTheme(theme) {
    try {
      if (theme === 'auto') {
        localStorage.removeItem('theme');
        applyTheme(getSystemTheme());
      } else {
        localStorage.setItem('theme', theme);
        applyTheme(theme);
      }
      updateToggle();
    } catch (e) {
      // localStorage not available, fallback to system theme
      applyTheme(getSystemTheme());
    }
  }
  
  function updateToggle() {
    const btn = document.getElementById('theme-toggle');
    if (btn) {
      btn.textContent = getCurrentTheme() === 'dark' ? '☀︎' : '☾';
    }
  }

  // Initialize theme
  const currentTheme = getCurrentTheme();
  applyTheme(currentTheme);

  document.addEventListener('DOMContentLoaded', function() {
    updateToggle();
    const btn = document.getElementById('theme-toggle');
    if (btn) {
      btn.addEventListener('click', function() {
        const next = getCurrentTheme() === 'dark' ? 'light' : 'dark';
        // Back to the system's own theme? Then follow the system again
        setTheme(next === getSystemTheme() ? 'auto' : next);
      });
    }
  });

  // Listen for system preference changes
  if (window.matchMedia) {
    window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', function() {
      if (!getStoredTheme()) {
        applyTheme(getSystemTheme());
        updateToggle();
      }
    });
  }

})();
                    "#))
                }
            }
            body class=[body_class] {
                header {
                    a class="logo" href="/" { "at://🧑‍🍳" }
                    div class="nav-links" {
                        button class="theme-toggle" id="theme-toggle" title="Toggle theme" { "☾" }
                        @if let Some(handle) = user_handle {
                            a href="/profile" { (handle) }
                        } @else {
                            a href="/login" { "Log in" }
                        }
                    }
                }
                (content)
            }
        }
    }
}

/// The server doesn't know what time it is for the reader, so the browser picks.
const GREETING_JS: &str = r#"
(function() {
  const hour = new Date().getHours();
  document.getElementById('greeting-question').textContent =
    hour < 5 ? 'Midnight snack?' :
    hour < 11 ? "What's for breakfast?" :
    hour < 15 ? "What's for lunch?" :
    hour < 18 ? 'Something sweet?' :
    hour < 22 ? "What's for dinner?" :
    'Midnight snack?';
})();
"#;

/// Flicks through the recipe names on the page, then opens the one it stops at.
const SURPRISE_JS: &str = r#"
(function() {
  const button = document.getElementById('surprise');
  button.addEventListener('click', () => {
    const links = [...document.querySelectorAll('.recipe-row:not([hidden]) .recipe-row-title')];
    const start = Math.floor(Math.random() * links.length);
    const display = document.querySelector('.greeting, .list-banner h1');
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
      links[start].click();
      return;
    }

    // Keep the size, so the names don't move the page
    const size = display.getBoundingClientRect();
    const original = [...display.childNodes];
    display.style.flexBasis = Math.floor(size.width) + 'px';
    display.style.height = size.height + 'px';
    display.classList.add('flicking');
    button.disabled = true;

    let flicks = 0;
    const interval = setInterval(() => {
      const link = links[(start + flicks) % links.length];
      display.textContent = link.textContent;
      if (++flicks < 8) return;
      clearInterval(interval);
      link.click();
    }, 70);

    // The back button can show this page again as it was left
    window.addEventListener('pagehide', () => {
      clearInterval(interval);
      display.replaceChildren(...original);
      display.removeAttribute('style');
      display.classList.remove('flicking');
      button.disabled = false;
    }, { once: true });
  });
})();
"#;

/// Languages a recipe can be written in, by their own names.
const LANGUAGES: &[(&str, &str)] = &[
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("hu", "Magyar"),
    ("nl", "Nederlands"),
    ("no", "Norsk"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("ro", "Română"),
    ("fi", "Suomi"),
    ("sv", "Svenska"),
    ("tr", "Türkçe"),
    ("el", "Ελληνικά"),
    ("uk", "Українська"),
    ("ar", "العربية"),
    ("hi", "हिन्दी"),
    ("zh", "中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
];

/// The entry in LANGUAGES for a language tag. Regions are ignored: "pt-BR" is "pt".
fn known_language(tag: Option<&str>) -> Option<&'static (&'static str, &'static str)> {
    let code = tag?.split('-').next()?.to_lowercase();
    LANGUAGES.iter().find(|(known, _)| *known == code)
}

/// Which languages this browser wants recipes in: those ticked on the profile, or
/// else the browser's own. An empty list means all of them.
const RECIPE_LANGUAGES_JS: &str = r#"
function recipeLanguages() {
  const saved = localStorage.getItem('recipe-languages');
  if (saved !== null) return saved.split(',').filter(Boolean);
  return navigator.languages.map(tag => tag.split('-')[0].toLowerCase());
}
"#;

/// Hides recipes in other languages. Recipes without a known language always show,
/// and so does everything if there is nothing in the wanted languages.
const HOME_LANGUAGE_JS: &str = r#"
(function() {
  const wanted = recipeLanguages();
  const rows = [...document.querySelectorAll('.recipe-row[data-language]')];
  if (!rows.some(row => wanted.includes(row.dataset.language))) return;
  const others = rows.filter(row => !wanted.includes(row.dataset.language));
  if (others.length === 0) return;
  others.forEach(row => { row.hidden = true; });

  // "11 more in Português" shows them after the others, for this visit only
  const names = [...new Set(others.map(row => row.dataset.languageName))];
  const more = document.getElementById('more-languages');
  const button = more.querySelector('button');
  button.textContent = others.length + ' more in ' + new Intl.ListFormat('en').format(names);
  more.hidden = false;
  button.addEventListener('click', () => {
    others.forEach(row => { row.hidden = false; row.parentNode.append(row); });
    more.hidden = true;
    others[0].querySelector('a').focus({ preventScroll: true });
  });
})();
"#;

const LANGUAGE_SETTINGS_JS: &str = r#"
(function() {
  const boxes = [...document.querySelectorAll('.language-settings input')];
  const wanted = recipeLanguages();
  boxes.forEach(box => {
    box.checked = wanted.includes(box.value);
    box.addEventListener('change', () => {
      localStorage.setItem('recipe-languages', boxes.filter(box => box.checked).map(box => box.value).join(','));
    });
  });
})();
"#;

/// The recipe languages part of your own profile. `tags` are the languages of all
/// recipes on AtChef; with fewer than two there is nothing to choose.
pub fn language_settings(tags: &[String]) -> Markup {
    let present: Vec<_> = LANGUAGES
        .iter()
        .filter(|(code, _)| tags.iter().any(|tag| known_language(Some(tag)).is_some_and(|(c, _)| c == code)))
        .collect();
    html! {
        @if present.len() > 1 {
            div class="section-header" { h2 { "Recipe languages" } }
            div class="language-settings" {
                @for (code, name) in present {
                    label { input type="checkbox" value=(code); span lang=(code) { (name) } }
                }
            }
            p class="meta" { "What you see on the home page. Tick none to see every language." }
            script { (PreEscaped(RECIPE_LANGUAGES_JS)) (PreEscaped(LANGUAGE_SETTINGS_JS)) }
        }
    }
}

pub fn recipe_list(recipes: &[RecipeRow], user: Option<&crate::oauth::AuthenticatedUser>) -> Markup {
    let name = user.map(|u| {
        u.profile.as_ref().and_then(|p| p.display_name.as_deref()).unwrap_or(&u.handle)
    });
    html! {
        div class="welcome-card home" {
            @if let Some(name) = name {
                div class="greeting" { "Hi, " strong { (name) } ". " span id="greeting-question" { "Ready to cook?" } }
                script { (PreEscaped(GREETING_JS)) }
            } @else {
                div class="greeting" { "Create and share your recipes." }
            }
            div class="home-actions" {
                @if user.is_some() {
                    a href="/recipe/new" class="home-btn" { "+ New Recipe" }
                } @else {
                    a href="/login" class="home-btn" { "Log in" }
                }
                @if recipes.len() > 1 { (random_recipe_button()) }
            }
        }

        @if recipes.is_empty() {
            p { "The pot's empty." }
        }
        (recipe_rows(recipes))
        p id="more-languages" class="more-languages" hidden { button type="button" class="link-button" {} }
        script { (PreEscaped(RECIPE_LANGUAGES_JS)) (PreEscaped(HOME_LANGUAGE_JS)) }
    }
}

/// Opens one of the recipes shown on the page.
pub fn random_recipe_button() -> Markup {
    html! {
        button type="button" id="surprise" class="home-btn secondary" { "Surprise me" }
        script { (PreEscaped(SURPRISE_JS)) }
    }
}

/// Recipes with their opening steps, on the home page and in lists.
pub fn recipe_rows<'a>(recipes: impl IntoIterator<Item = &'a RecipeRow>) -> Markup {
    html! {
        // Safari only announces a list without bullets as one when it has the role
        ul class="recipe-rows" role="list" {
            @for recipe in recipes { (recipe_row(recipe)) }
        }
    }
}

fn recipe_row(recipe: &RecipeRow) -> Markup {
    let language = known_language(recipe.language.as_deref());
    html! {
        li class="recipe-row" data-language=[language.map(|(code, _)| code)] data-language-name=[language.map(|(_, name)| name)] {
            a class="recipe-row-title" lang=[&recipe.language] href=(format!("/profile/{}/recipe/{}", recipe.author_handle, recipe.rkey)) { (&recipe.name) }
            p class="recipe-excerpt" lang=[&recipe.language] { (recipe_excerpt(&recipe.content)) }
            (time_line(recipe.time, recipe.prep_time))
            div class="recipe-row-meta" {
                @if recipe.time > 0 { (format_minutes(recipe.time)) " · " }
                a href=(format!("/profile/{}", recipe.author_handle)) { (&recipe.author_handle) }
            }
        }
    }
}

/// A line as long as the recipe takes: preparation, then the rest. Every line has the
/// same scale, so recipes can be compared. Two hours or more fill the row.
fn time_line(time: i64, prep_time: i64) -> Markup {
    const FULL_ROW_MINUTES: f64 = 120.0;
    if time <= 0 {
        return html! {};
    }
    let line = (time as f64 / FULL_ROW_MINUTES).min(1.0) * 100.0;
    let prep = line * prep_time.clamp(0, time) as f64 / time as f64;
    html! {
        div class="time-line" aria-hidden="true" {
            span class="prep" style=(format!("width:{prep:.1}%")) {}
            span class="cook" style=(format!("width:{:.1}%", line - prep)) {}
        }
    }
}

/// The opening of a recipe, highlighted like the recipe page but without amounts.
/// CSS cuts it to three lines; the limit only keeps the page small.
fn recipe_excerpt(content: &str) -> Markup {
    use cooklang::model::{Content, Item};
    const MAX_CHARS: usize = 300;

    let Ok((recipe, _)) = cooklang::parse(content).into_result() else {
        return html! { (content.chars().take(MAX_CHARS).collect::<String>()) };
    };

    let mut html = String::new();
    let mut length = 0;
    let mut add = |class: &str, text: &str| {
        length += text.chars().count();
        if class.is_empty() {
            html.push_str(&html_escape(text));
        } else {
            html.push_str(&format!("<span class=\"{class}\">{}</span>", html_escape(text)));
        }
        length
    };

    let steps = recipe.sections.iter().flat_map(|s| &s.content).filter_map(|c| match c {
        Content::Step(step) => Some(step),
        Content::Text(_) => None,
    });
    for step in steps {
        // Skip lines like "Start by making the dahl"
        if step.items.iter().all(|item| matches!(item, Item::Text { .. })) {
            continue;
        }
        for item in &step.items {
            match item {
                Item::Text { value } => add("", value),
                Item::Ingredient { index } => {
                    let ing = &recipe.ingredients[*index];
                    add("ingredient", ing.alias.as_deref().unwrap_or(&ing.name))
                }
                Item::Cookware { index } => {
                    let cw = &recipe.cookware[*index];
                    add("equipment", cw.alias.as_deref().unwrap_or(&cw.name))
                }
                Item::Timer { index } => match &recipe.timers[*index].quantity {
                    Some(qty) => add("timer", &qty.to_string()),
                    None => add("", recipe.timers[*index].name.as_deref().unwrap_or_default()),
                },
                Item::InlineQuantity { index } => add("", &recipe.inline_quantities[*index].to_string()),
            };
        }
        if add("", " ") > MAX_CHARS {
            break;
        }
    }
    PreEscaped(html)
}

fn format_minutes(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

const RECIPE_PAGE_JS: &str = r#"
(function() {
  // Tap what you need to cross it off
  var tags = [...document.querySelectorAll('.ingredient-tags button')];
  tags.forEach(function(tag) {
    tag.addEventListener('click', function() {
      tag.setAttribute('aria-pressed', tag.getAttribute('aria-pressed') !== 'true');
      var all = tags.every(function(t) { return t.getAttribute('aria-pressed') === 'true'; });
      document.getElementById('all-gathered').textContent = all ? 'Mise en place. Off you go.' : '';
    });
  });

  // Keep the screen on while cooking. The browser drops the lock whenever the
  // page is hidden, so ask again when it comes back.
  var awake = document.getElementById('keep-awake');
  var awakeBox = awake.querySelector('input');
  var wakeLock = null;

  async function updateWakeLock() {
    if (!('wakeLock' in navigator)) return;
    if (!awakeBox.checked) {
      if (wakeLock) wakeLock.release();
      wakeLock = null;
    } else if (!document.hidden && (!wakeLock || wakeLock.released)) {
      try {
        wakeLock = await navigator.wakeLock.request('screen');
      } catch (e) {
        awakeBox.checked = false; // e.g. battery saver
      }
    }
  }
  awake.hidden = !('wakeLock' in navigator);
  awakeBox.addEventListener('change', updateWakeLock);
  document.addEventListener('visibilitychange', updateWakeLock);

  // Browsers only allow sound that was set up during a tap
  var audio = null;
  function prepareSound() {
    var AudioContext = window.AudioContext || window.webkitAudioContext;
    if (!AudioContext) return;
    audio = audio || new AudioContext();
    audio.resume();
  }
  // A kitchen bell, three times so it's heard over the extractor fan. The second,
  // higher tone fades faster, which is what makes it sound like metal.
  function ding() {
    if (!audio) return;
    for (var i = 0; i < 3; i++) {
      var start = audio.currentTime + i * 0.9;
      [[1568, 0.5, 1.6], [4234, 0.2, 0.6]].forEach(function([frequency, volume, length]) {
        var tone = audio.createOscillator();
        var fade = audio.createGain();
        tone.frequency.value = frequency;
        fade.gain.setValueAtTime(volume, start);
        fade.gain.exponentialRampToValueAtTime(0.001, start + length);
        tone.connect(fade).connect(audio.destination);
        tone.start(start);
        tone.stop(start + length);
      });
    }
  }
  function notify(label) {
    // iPhone has no Notification in normal tabs, and Android throws on creating one
    try {
      if (Notification.permission === 'granted') {
        new Notification('AtChef', { body: label + ' timer done' });
      }
    } catch (e) {}
  }

  function formatTime(s) {
    var h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
    var tail = String(sec).padStart(2, '0');
    return h > 0 ? h + ':' + String(m).padStart(2, '0') + ':' + tail : m + ':' + tail;
  }

  document.querySelectorAll('.timer[data-seconds]').forEach(function(button) {
    var seconds = parseInt(button.dataset.seconds, 10);
    var idleText = button.textContent;
    var label = idleText.replace('⏱', '').trim();
    var interval = null;

    function stop(text) {
      clearInterval(interval);
      interval = null;
      button.textContent = text;
      button.classList.remove('timer-running', 'timer-ending');
    }

    button.addEventListener('click', function() {
      if (interval) {
        if (confirm('Stop the ' + label + ' timer?') && interval) stop(idleText);
        return;
      }
      prepareSound();
      if ('Notification' in window && Notification.permission === 'default') {
        Notification.requestPermission();
      }
      awakeBox.checked = true;
      updateWakeLock();

      // Count towards a fixed end time: background tabs skip ticks
      var end = Date.now() + seconds * 1000;
      function tick() {
        var remaining = Math.ceil((end - Date.now()) / 1000);
        if (remaining > 0) {
          button.textContent = '⏱ ' + formatTime(remaining);
          button.style.setProperty('--elapsed', (1 - remaining / seconds) * 100 + '%');
          button.classList.toggle('timer-ending', remaining <= 10);
          return;
        }
        stop('✅ ' + label);
        button.classList.add('timer-done');
        ding();
        notify(label);
      }
      button.classList.remove('timer-done');
      button.classList.add('timer-running');
      interval = setInterval(tick, 250);
      tick();
    });
  });
})();
"#;

fn short_units(quantity: &str) -> String {
    quantity
        .replace("tablespoons", "tbsp")
        .replace("tablespoon", "tbsp")
        .replace("teaspoons", "tsp")
        .replace("teaspoon", "tsp")
}

pub fn recipe_page(recipe: &RecipeDetail, is_owner: bool, add_to_list: Markup) -> Markup {
    let (rendered_content, ingredients, equipment) = parse_and_render_cooklang(&recipe.content);

    html! {
        @if let Some(image_cid) = &recipe.image_cid {
            img src=(format!("/blob/{}", image_cid)) alt=(&recipe.name) class="recipe-image";
        }

        h1 lang=[&recipe.language] { (&recipe.name) }
        div class="meta" {
            "by " (render_author_link(&recipe.author)) " · " (&recipe.time_ago)
            @if is_owner {
                " · "
                a href=(format!("/profile/{}/recipe/{}/edit", recipe.author.handle, recipe.id)) { "Edit" }
            }
            (add_to_list)
        }

        @if let Some(desc) = &recipe.description {
            p class="description" lang=[&recipe.language] { (desc) }
        }

        div class="recipe-info-bar" {
            @match (recipe.prep_time, recipe.cook_time) {
                (Some(prep), Some(cook)) => {
                    span class="recipe-info-item" { "Prep " strong { (prep) " min" } }
                    span class="recipe-info-item" { "Cook " strong { (cook) " min" } }
                }
                (Some(prep), None) => {
                    span class="recipe-info-item" { "Prep " strong { (prep) " min" } }
                }
                (None, Some(cook)) => {
                    span class="recipe-info-item" { "Cook " strong { (cook) " min" } }
                }
                (None, None) => {
                    span class="recipe-info-item" { "Time " strong { (recipe.time) " min" } }
                }
            }
            span class="recipe-info-item" { "Serves " strong { (recipe.portions) } }
        }

        @if !ingredients.is_empty() || !equipment.is_empty() {
            div class="section-header" {
                h2 { "What you need" }
            }
            ul class="ingredient-tags" lang=[&recipe.language] {
                @for (name, qty) in &ingredients {
                    li {
                        button type="button" aria-pressed="false" {
                            (name)
                            @if !qty.is_empty() {
                                span class="amount" { " " (short_units(qty)) }
                            }
                        }
                    }
                }
                @for item in &equipment {
                    li { button type="button" class="equipment" aria-pressed="false" { (item) } }
                }
            }
            p class="all-gathered" id="all-gathered" role="status" {}
        }

        div class="section-header" {
            h2 { "Instructions" }
            label class="keep-awake" id="keep-awake" hidden {
                input type="checkbox";
                "Keep screen on"
            }
        }
        div id="recipe-content" lang=[&recipe.language] {
            (rendered_content)
        }

        @if !recipe.comments.is_empty() {
            div class="comments" {
                h2 { "Comments (" (recipe.comments.len()) ")" }
                (render_comments(&recipe.comments))
            }
        }

        script { (PreEscaped(RECIPE_PAGE_JS)) }
    }
}

fn render_author_link(author: &AuthorInfo) -> Markup {
    html! {
        a href=(format!("/profile/{}", author.handle)) {
            (author.handle)
        }
    }
}

fn render_comments(comments: &[Comment]) -> Markup {
    html! {
        @for comment in comments {
            div class="comment" {
                div class="comment-meta" {
                    (render_author_link(&comment.author)) " · " (&comment.time_ago)
                }
                div class="comment-text" { (&comment.text) }
                @if !comment.children.is_empty() {
                    div class="comment-children" {
                        (render_comments(&comment.children))
                    }
                }
            }
        }
    }
}

pub fn public_profile_page(
    handle: &str,
    recipes: &[RecipeRow],
    lists: Markup,
    settings: Markup,
    is_owner: bool,
    display_name: Option<&str>,
    description: Option<&str>,
    avatar_url: Option<&str>,
    is_atchef_member: bool,
    on_bluesky: bool,
) -> Markup {
    html! {
        div class="profile-header" {
            @if let Some(url) = avatar_url {
                img src=(url) alt="";
            }
            div {
                h1 { (display_name.unwrap_or(handle)) }
                p class="meta" {
                    @if display_name.is_some() { "@" (handle) }
                    @if display_name.is_some() && is_atchef_member { " · " }
                    @if is_atchef_member { "👨‍🍳 Certified Chef" }
                }
            }
        }
        @if on_bluesky || is_owner {
            div class="profile-actions" {
                @if on_bluesky {
                    a href=(format!("https://bsky.app/profile/{}", handle)) class="home-btn secondary" target="_blank" rel="noopener" { "🦋 Bluesky profile" }
                }
                @if is_owner {
                    form method="post" action="/logout" {
                        button type="submit" class="home-btn secondary" { "Sign out" }
                    }
                }
            }
        }
        @if let Some(bio) = description {
            p class="profile-bio" { (bio) }
        }

        (lists)

        div class="section-header" {
            h2 { "Recipes " span class="count" { (recipes.len()) } }
            @if is_owner {
                a href="/recipe/new" class="home-btn" { "+ New Recipe" }
            }
        }
        @if recipes.is_empty() {
            p class="meta" { "The pot's empty." }
        }
        ul class="profile-list" {
            @for recipe in recipes {
                li {
                    a href=(format!("/profile/{}/recipe/{}", handle, recipe.rkey)) { (&recipe.name) }
                    div class="profile-list-meta" {
                        @if recipe.time > 0 { span { (format_minutes(recipe.time)) } }
                        @if is_owner {
                            a href=(format!("/profile/{}/recipe/{}/edit", handle, recipe.rkey)) { "Edit" }
                            form method="post" action=(format!("/profile/{}/recipe/{}/delete", handle, recipe.rkey)) {
                                button type="submit" class="link-button" onclick="return confirm('Delete this recipe?')" { "Delete" }
                            }
                        }
                    }
                }
            }
        }

        (settings)
    }
}

/// `what` is what someone ate: a page, a recipe...
pub fn not_found_page(what: &str) -> Markup {
    html! {
        h1 { "Someone ate this " (what) }
        p { "It doesn't exist, or it was deleted." }
        p { a href="/" { "Back to home" } }
    }
}

pub fn login_page(error: Option<&str>) -> Markup {
    html! {
        h1 { "Sign in" }
        p { "Sign in with your Bluesky account to share recipes." }

        @if let Some(err) = error {
            p class="error" { (err) }
        }

        form method="post" action="/login" class="login-form" {
            input type="text" name="handle" placeholder="you.bsky.social" required autofocus;
            button type="submit" { "Sign in" }
        }
    }
}

pub struct RecipeFields<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub portions: u64,
    pub prep_time: u64,
    pub cook_time: u64,
    pub content: &'a str,
    pub image_cid: Option<&'a str>,
    /// Empty if the recipe has none, None to suggest the browser's
    pub language: Option<&'a str>,
}

impl RecipeFields<'_> {
    pub const EMPTY: RecipeFields<'static> = RecipeFields {
        name: "",
        description: "",
        portions: 4,
        prep_time: 15,
        cook_time: 30,
        content: "",
        image_cid: None,
        language: None,
    };
}

const CONTENT_PLACEHOLDER: &str = "Mix @bread flour{500%g} and @water{350%g}.\n\nAdd @sourdough starter{100%g} and @salt{10%g}.\n\nBake in #Dutch oven{} for ~{25%minutes}.";

pub fn recipe_form_page(fields: &RecipeFields, error: Option<&str>) -> Markup {
    html! {
        h1 { "New Recipe" }

        @if let Some(err) = error {
            p class="error" { (err) }
        }

        form method="post" action="/recipe/new" class="recipe-form" enctype="multipart/form-data" {
            div class="parse-box" {
                p { strong { "✨ Autofill from a photo or link" } br; "Got it in a cookbook, on a card or on a website? We'll fill in the form for you." }
                input type="file" id="parse-image" accept="image/png,image/jpeg,image/webp";
                label for="parse-image" class="home-btn secondary" { "Choose photo" }
                div class="parse-link" {
                    // Not type="url": that would keep the recipe from saving if this isn't valid
                    input type="text" inputmode="url" id="parse-link" placeholder="or paste a link" aria-label="Link to a recipe" autocomplete="off" autocapitalize="off";
                    button type="button" id="parse-link-btn" class="home-btn secondary" { "Use link" }
                }
                span id="parse-status" class="parse-status" role="status" {}
            }

            (recipe_fields(fields))

            div class="form-actions" {
                button type="submit" class="btn-primary" { "Create Recipe" }
                a href="/" class="btn-secondary" { "Cancel" }
            }
        }

        script { (PreEscaped(RECIPE_FORM_JS)) }
    }
}

pub fn edit_recipe_form_page(
    handle: &str,
    rkey: &str,
    fields: &RecipeFields,
    error: Option<&str>,
) -> Markup {
    let recipe_url = format!("/profile/{}/recipe/{}", handle, rkey);
    html! {
        h1 { "Edit Recipe" }

        @if let Some(err) = error {
            p class="error" { (err) }
        }

        form method="post" action=(format!("{}/edit", recipe_url)) class="recipe-form" enctype="multipart/form-data" {
            (recipe_fields(fields))

            div class="form-actions" {
                button type="submit" class="btn-primary" { "Save Changes" }
                a href=(recipe_url) class="btn-secondary" { "Cancel" }
            }
        }

        script { (PreEscaped(RECIPE_FORM_JS)) }
    }
}

fn recipe_fields(fields: &RecipeFields) -> Markup {
    html! {
        div class="form-group" {
            label for="name" { "Recipe Name" }
            input type="text" id="name" name="name" value=(fields.name) placeholder="e.g., Perfect Sourdough Bread" required;
        }

        div class="form-group" {
            label for="description" { "Description " span class="form-note" { "(optional)" } }
            textarea id="description" name="description" rows="2" { (fields.description) }
        }

        div class="form-group" {
            label for="recipe-image" { "Photo " span class="form-note" { "(optional)" } }
            div id="image-preview" class="image-preview" hidden[fields.image_cid.is_none()] {
                img id="preview-img" alt="Recipe photo" src=[fields.image_cid.map(|cid| format!("/blob/{}", cid))];
                button type="button" id="remove-image" class="remove-image-btn" aria-label="Undo photo choice" hidden { "✕" }
            }
            input type="file" id="recipe-image" name="recipe-image" accept="image/png,image/jpeg,image/webp";
        }

        div class="form-row" {
            div class="form-group" {
                label for="portions" { "Servings" }
                input type="number" id="portions" name="portions" min="1" value=(fields.portions) required;
            }
            div class="form-group" {
                label for="prep_time" { "Prep (min)" }
                input type="number" id="prep_time" name="prep_time" min="0" value=(fields.prep_time) required;
            }
            div class="form-group" {
                label for="cook_time" { "Cook (min)" }
                input type="number" id="cook_time" name="cook_time" min="0" value=(fields.cook_time) required;
            }
        }

        div class="form-group" {
            label for="content" { "Recipe" }
            div class="editor-tabs" {
                button type="button" class="editor-tab active" data-tab="write" { "Write" }
                button type="button" class="editor-tab" data-tab="preview" { "Preview" }
            }
            div class="editor-panel active" data-panel="write" {
                textarea id="content" name="content" rows="15" placeholder=(CONTENT_PLACEHOLDER) required { (fields.content) }
            }
            div class="editor-panel" data-panel="preview" {
                div class="preview-section" {
                    div id="preview-content" class="preview-content" {}
                    div id="preview-ingredients" class="preview-ingredients" {}
                }
            }
            p class="help-text" {
                "Use "
                code { "@ingredient{amount%unit}" }
                " for ingredients, "
                code { "#equipment{}" }
                " for equipment, and "
                code { "~{10%minutes}" }
                " for timers."
            }
        }

        p class="language-line" {
            label for="language" { "Written in " }
            select id="language" name="language" data-suggest[fields.language.is_none()] {
                option value="" { "choose a language" }
                @for (code, name) in LANGUAGES {
                    option value=(code) selected[fields.language == Some(*code)] { (name) }
                }
                // Set by another app, such as "pt-BR": keep it
                @if let Some(other) = fields.language.filter(|l| !l.is_empty() && !LANGUAGES.iter().any(|(code, _)| code == l)) {
                    option value=(other) selected { (known_language(Some(other)).map_or("Other", |(_, name)| name)) " (" (other) ")" }
                }
            }
        }
    }
}

pub fn chefs_page(users: &[UserRow]) -> Markup {
    let count = users.len();
    let chef_text = if count == 1 { "chef" } else { "chefs" };

    html! {
        h1 { "Chefs on AtChef" }
        p class="meta" { (count) " " (chef_text) " on the platform" }

        @if users.is_empty() {
            p { "No chefs yet. " a href="/login" { "Sign in" } " to be the first!" }
        }
        @else {
            ul class="chef-list" {
                @for user in users {
                    li class="chef-item" {
                        a href=(format!("/profile/{}", user.handle)) { (user.handle) }
                        span class="meta" { " · joined " (format_time_ago(&user.joined_at)) }
                    }
                }
            }
        }
    }
}

fn format_time_ago(dt: &chrono::DateTime<chrono::Utc>) -> String {
    let now = chrono::Utc::now();
    let duration = now.signed_duration_since(*dt);

    if duration.num_seconds() < 60 {
        "just now".to_string()
    } else if duration.num_seconds() < 3600 {
        format!("{} min ago", duration.num_minutes())
    } else if duration.num_days() < 1 {
        format!("{} hours ago", duration.num_hours())
    } else if duration.num_days() < 30 {
        format!("{} days ago", duration.num_days())
    } else if duration.num_days() < 365 {
        format!("{} months ago", duration.num_days() / 30)
    } else {
        format!("{} years ago", duration.num_days() / 365)
    }
}

const RECIPE_FORM_JS: &str = r#"
document.addEventListener('DOMContentLoaded', function() {
    const contentTextarea = document.getElementById('content');
    const previewContent = document.getElementById('preview-content');
    const previewIngredients = document.getElementById('preview-ingredients');
    const tabs = document.querySelectorAll('.editor-tab');
    const panels = document.querySelectorAll('.editor-panel');

    // Tab switching
    tabs.forEach(tab => {
        tab.addEventListener('click', function() {
            const targetTab = this.getAttribute('data-tab');

            // Update tab styles
            tabs.forEach(t => t.classList.remove('active'));
            this.classList.add('active');

            // Show/hide panels
            panels.forEach(panel => {
                if (panel.getAttribute('data-panel') === targetTab) {
                    panel.classList.add('active');
                } else {
                    panel.classList.remove('active');
                }
            });

            // Update preview when switching to preview tab
            if (targetTab === 'preview') {
                updatePreview();
            }
        });
    });

    function parseCooklang(text) {
        const ingredients = new Map();
        const equipment = new Set();
        const timers = [];

        // Parse ingredients: @name{amount%unit}
        const ingredientRegex = /@([^@{]+)\{([^}]*)\}/g;
        let match;
        while ((match = ingredientRegex.exec(text)) !== null) {
            const name = match[1].trim();
            const amountSpec = match[2].trim();
            if (amountSpec) {
                const parts = amountSpec.split('%');
                const amount = parts[0];
                const unit = parts[1] || '';
                const key = unit ? `${name} (${unit})` : name;
                if (!ingredients.has(key)) {
                    ingredients.set(key, { name, amount, unit, count: 0 });
                }
                ingredients.get(key).count++;
            } else {
                if (!ingredients.has(name)) {
                    ingredients.set(name, { name, amount: '', unit: '', count: 0 });
                }
                ingredients.get(name).count++;
            }
        }

        // Parse equipment: #name{}
        const equipmentRegex = /#([^#{]+)\{/g;
        while ((match = equipmentRegex.exec(text)) !== null) {
            equipment.add(match[1].trim());
        }

        // Parse timers: ~{time}
        const timerRegex = /~\{([^}]+)\}/g;
        while ((match = timerRegex.exec(text)) !== null) {
            timers.push(match[1].trim());
        }

        return { ingredients, equipment, timers };
    }

    function renderCooklang(text) {
        let html = '';
        const lines = text.split('\n');

        for (const line of lines) {
            if (!line.trim()) {
                html += '<br>';
                continue;
            }

            let rendered = line;

            // Render ingredients with highlighting
            rendered = rendered.replace(/@([^@{]+)\{([^}]*)\}/g, (match, name, spec) => {
                const amount = spec.replace('%', ' ');
                const display = amount ? `${name} <span class="amount">${amount}</span>` : name;
                return `<span class="ingredient">${display}</span>`;
            });

            // Render equipment
            rendered = rendered.replace(/#([^#{]+)\{([^}]*)\}/g, (match, name) => {
                return `<span class="equipment">${name}</span>`;
            });

            // Render timers
            rendered = rendered.replace(/~\{([^}]+)\}/g, (match, time) => {
                return `<span class="timer">⏱ ${time.replace('%', ' ')}</span>`;
            });

            html += `<p>${rendered}</p>`;
        }

        return html;
    }

    function updatePreview() {
        // Escaped, because the preview is inserted as HTML
        const text = contentTextarea.value.replace(/&/g, '&amp;').replace(/</g, '&lt;');
        if (!text.trim()) {
            previewContent.innerHTML = '<p class="preview-placeholder">Start typing to see a preview of your recipe...</p>';
            previewIngredients.innerHTML = '';
            return;
        }

        const parsed = parseCooklang(text);

        // Render content
        previewContent.innerHTML = renderCooklang(text);

        // Render ingredients list
        let ingredientsHtml = '';
        if (parsed.ingredients.size > 0) {
            ingredientsHtml += '<h3>Ingredients</h3><ul>';
            for (const [key, info] of parsed.ingredients) {
                const amountDisplay = info.amount ? `${info.amount}${info.unit ? ' ' + info.unit : ''}` : '';
                const countDisplay = info.count > 1 ? ` (×${info.count})` : '';
                ingredientsHtml += `<li>${info.name}${amountDisplay ? ` <span class="amount">${amountDisplay}</span>` : ''}${countDisplay}</li>`;
            }
            ingredientsHtml += '</ul>';
        }

        if (parsed.equipment.size > 0) {
            ingredientsHtml += '<h3>Equipment</h3><ul>';
            for (const item of parsed.equipment) {
                ingredientsHtml += `<li>${item}</li>`;
            }
            ingredientsHtml += '</ul>';
        }

        previewIngredients.innerHTML = ingredientsHtml;
    }

    contentTextarea.addEventListener('input', updatePreview);
    updatePreview();

    // Image upload preview functionality
    const imageInput = document.getElementById('recipe-image');
    const imagePreview = document.getElementById('image-preview');
    const previewImg = document.getElementById('preview-img');
    const removeImageBtn = document.getElementById('remove-image');

    const currentImage = previewImg.getAttribute('src'); // set when editing

    function resetImage() {
        imageInput.value = '';
        imagePreview.hidden = !currentImage;
        removeImageBtn.hidden = true;
        if (currentImage) previewImg.src = currentImage;
    }

    // Re-save the photo small enough to publish. This also drops its metadata:
    // phones store the GPS location in photos, and recipes are public.
    async function preparePhoto(file) {
        const bitmap = await createImageBitmap(file);
        for (const maxSide of [1600, 1200, 800]) {
            const scale = Math.min(1, maxSide / Math.max(bitmap.width, bitmap.height));
            const canvas = document.createElement('canvas');
            canvas.width = Math.round(bitmap.width * scale);
            canvas.height = Math.round(bitmap.height * scale);
            const context = canvas.getContext('2d');
            context.fillStyle = '#fff'; // JPEG has no transparency
            context.fillRect(0, 0, canvas.width, canvas.height);
            context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
            const blob = await new Promise(resolve => canvas.toBlob(resolve, 'image/jpeg', 0.85));
            if (blob && blob.size <= 1000000) {
                return new File([blob], 'photo.jpg', { type: 'image/jpeg' });
            }
        }
        throw new Error('photo is still too large');
    }

    const submitBtn = document.querySelector('.recipe-form [type="submit"]');
    imageInput.addEventListener('change', async function() {
        const file = imageInput.files[0];
        if (!file) return resetImage();
        submitBtn.disabled = true; // never upload the original
        try {
            const photo = await preparePhoto(file);
            const files = new DataTransfer();
            files.items.add(photo);
            imageInput.files = files.files;
            previewImg.src = URL.createObjectURL(photo);
            imagePreview.hidden = false;
            removeImageBtn.hidden = false;
        } catch (err) {
            alert("Sorry, we couldn't use that photo. Please try another one.");
            resetImage();
        } finally {
            submitBtn.disabled = false;
        }
    });
    removeImageBtn.addEventListener('click', resetImage);

    // Autofill from a photo or link via the LLM parser
    const languageSelect = document.getElementById('language');
    function setLanguage(tag) {
        const code = (tag || '').split('-')[0].toLowerCase();
        if ([...languageSelect.options].some(option => option.value === code)) languageSelect.value = code;
    }
    if (languageSelect.hasAttribute('data-suggest')) setLanguage(navigator.language);

    const parseInput = document.getElementById('parse-image');
    const parseLink = document.getElementById('parse-link');
    const parseLinkBtn = document.getElementById('parse-link-btn');
    const parseStatus = document.getElementById('parse-status');

    async function autofill(path, body, readingText) {
        if (contentTextarea.value.trim() && !confirm('Replace what you have written with this recipe?')) return;

        parseStatus.textContent = readingText;
        parseStatus.className = 'parse-status loading';
        parseInput.disabled = parseLinkBtn.disabled = true;

        try {
            const resp = await fetch(path, { method: 'POST', body });
            if (!resp.ok) {
                const msg = await resp.text();
                throw new Error(msg || ('Request failed (' + resp.status + ')'));
            }
            const data = await resp.json();

            if (data.name) document.getElementById('name').value = data.name;
            if (data.description) document.getElementById('description').value = data.description;
            if (data.portions) document.getElementById('portions').value = data.portions;
            if (typeof data.prep_time === 'number') document.getElementById('prep_time').value = data.prep_time;
            if (typeof data.cook_time === 'number') document.getElementById('cook_time').value = data.cook_time;
            if (data.language) setLanguage(data.language);
            if (data.content) {
                contentTextarea.value = data.content;
                updatePreview();
            }

            parseStatus.textContent = 'Done. Check it over before saving.';
            parseStatus.className = 'parse-status success';
        } catch (err) {
            parseStatus.textContent = err.message || 'Could not read that recipe.';
            parseStatus.className = 'parse-status error';
        } finally {
            parseInput.disabled = parseLinkBtn.disabled = false;
        }
    }

    if (parseInput) {
        parseInput.addEventListener('change', async function() {
            const file = parseInput.files[0];
            if (!file) return;
            const formData = new FormData();
            formData.append('image', file);
            await autofill('/recipe/parse-image', formData, 'Reading photo…');
            parseInput.value = ''; // so the same photo can be tried again
        });

        parseLinkBtn.addEventListener('click', function() {
            const url = parseLink.value.trim();
            if (!url) return parseLink.focus();
            autofill('/recipe/parse-link', new URLSearchParams({ url }), 'Reading page…');
        });
        parseLink.addEventListener('keydown', function(event) {
            if (event.key !== 'Enter') return;
            event.preventDefault(); // Enter would save the recipe
            parseLinkBtn.click();
        });
    }
});
"#;

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// Parse and render cooklang content.
// Returns (rendered HTML, ingredient list (name, qty_str), equipment list).
fn timer_quantity_to_seconds(qty: &cooklang::quantity::Quantity) -> Option<u64> {
    let unit = qty.unit().unwrap_or("").to_lowercase();
    let value = match qty.value() {
        cooklang::quantity::Value::Number(n) => n.value(),
        cooklang::quantity::Value::Range { start, .. } => start.value(),
        cooklang::quantity::Value::Text(_) => return None,
    };
    let multiplier = match unit.trim() {
        "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
        "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
        _ => return None,
    };
    Some((value * multiplier).round() as u64)
}

fn parse_and_render_cooklang(
    content: &str,
) -> (PreEscaped<String>, Vec<(String, String)>, Vec<String>) {
    use cooklang::model::{Content, Item};

    let (recipe, _) = match cooklang::parse(content).into_result() {
        Ok(r) => r,
        Err(_) => {
            // Fallback: plain text
            let mut html = String::new();
            for line in content.lines() {
                if line.trim().is_empty() {
                    html.push_str("<br>");
                } else {
                    html.push_str("<p>");
                    html.push_str(&html_escape(line));
                    html.push_str("</p>");
                }
            }
            return (PreEscaped(html), vec![], vec![]);
        }
    };

    let mut html = String::new();
    for section in &recipe.sections {
        if let Some(name) = &section.name {
            html.push_str(&format!("<h3>{}</h3>", html_escape(name)));
        }
        for content_item in &section.content {
            match content_item {
                Content::Step(step) => {
                    html.push_str(&format!(
                        "<p class=\"step\"><span class=\"step-number\">{}</span><span>",
                        step.number
                    ));
                    for item in &step.items {
                        match item {
                            Item::Text { value } => html.push_str(&html_escape(value)),
                            Item::Ingredient { index } => {
                                let ing = &recipe.ingredients[*index];
                                let name = ing.alias.as_deref().unwrap_or(&ing.name);
                                let display = match &ing.quantity {
                                    Some(qty) => format!(
                                        "{} <span class=\"amount\">{}</span>",
                                        html_escape(name),
                                        html_escape(&format!("{qty}"))
                                    ),
                                    None => html_escape(name),
                                };
                                html.push_str(&format!(
                                    "<span class=\"ingredient\">{display}</span>"
                                ));
                            }
                            Item::Cookware { index } => {
                                let cw = &recipe.cookware[*index];
                                let name = cw.alias.as_deref().unwrap_or(&cw.name);
                                html.push_str(&format!(
                                    "<span class=\"equipment\">{}</span>",
                                    html_escape(name)
                                ));
                            }
                            Item::Timer { index } => {
                                let timer = &recipe.timers[*index];
                                let display = match (&timer.quantity, &timer.name) {
                                    (Some(qty), _) => format!("{qty}"),
                                    (None, Some(name)) => name.clone(),
                                    (None, None) => String::new(),
                                };
                                let display = html_escape(&display);
                                let seconds = timer.quantity.as_ref().and_then(timer_quantity_to_seconds);
                                match seconds {
                                    Some(seconds) => html.push_str(&format!(
                                        "<button type=\"button\" class=\"timer\" data-seconds=\"{seconds}\">⏱ {display}</button>"
                                    )),
                                    None => html.push_str(&display),
                                }
                            }
                            Item::InlineQuantity { index } => {
                                let qty = &recipe.inline_quantities[*index];
                                html.push_str(&html_escape(&format!("{qty}")));
                            }
                        }
                    }
                    html.push_str("</span></p>");
                }
                Content::Text(text) => {
                    for line in text.lines() {
                        if line.trim().is_empty() {
                            html.push_str("<br>");
                        } else {
                            html.push_str("<p>");
                            html.push_str(&html_escape(line));
                            html.push_str("</p>");
                        }
                    }
                }
            }
        }
    }

    // Ingredients list, in cooking order: only definitions (skip re-uses of same ingredient)
    let mut ingredients: Vec<(String, String)> = Vec::new();
    let mut equipment: Vec<String> = Vec::new();

    for ing in &recipe.ingredients {
        if ing.relation.is_definition() {
            let name = ing.alias.as_deref().unwrap_or(&ing.name).to_string();
            let qty_str = ing
                .quantity
                .as_ref()
                .map(|q| format!("{q}"))
                .unwrap_or_default();
            // "@onion{1}" and later just "@onion{}" is the same onion
            if qty_str.is_empty() && ingredients.iter().any(|(listed, _)| *listed == name) {
                continue;
            }
            ingredients.push((name, qty_str));
        }
    }

    for cw in &recipe.cookware {
        use cooklang::model::ComponentRelation;
        if matches!(cw.relation, ComponentRelation::Definition { .. }) {
            let name = cw.alias.as_deref().unwrap_or(&cw.name).to_string();
            if !equipment.contains(&name) {
                equipment.push(name);
            }
        }
    }

    (PreEscaped(html), ingredients, equipment)
}

// ── Admin views ───────────────────────────────────────────────────────────────

pub fn admin_login_page(error: Option<&str>) -> Markup {
    html! {
        h1 { "Admin" }
        @if let Some(err) = error {
            p class="error" { (err) }
        }
        form method="post" action="/admin" class="login-form" {
            input type="password" name="token" placeholder="Admin token" required autofocus;
            button type="submit" { "Sign in" }
        }
    }
}

pub fn admin_dashboard_page(recipe_count: i64, blob_count: i64) -> Markup {
    html! {
        h1 { "Admin" }
        div class="meta" style="margin-bottom:24px;" {
            (recipe_count) " cached recipes · " (blob_count) " cached blobs"
        }
        div style="display:flex;flex-direction:column;gap:16px;" {
            div class="welcome-card" {
                h2 style="margin-top:0;" { "Clean stale recipes" }
                p { "Remove recipes from the local cache that no longer exist on the AT Protocol PDS." }
                form method="post" action="/admin/cleanup" {
                    button type="submit" class="btn-primary" { "Run cleanup" }
                }
            }
            div class="welcome-card" {
                h2 style="margin-top:0;" { "Fix stale image cache" }
                p { "Remove cached recipe entries where the image MIME type is set but the CID is missing (leftover from before image support was added). They will be re-fetched from the PDS on next view." }
                form method="post" action="/admin/fix-image-cache" {
                    button type="submit" class="btn-primary" { "Fix image cache" }
                }
            }
        }
    }
}

pub fn admin_cleanup_result_page(authors: usize, deleted: usize, errors: &[String]) -> Markup {
    html! {
        h1 { "Cleanup result" }
        p {
            "Checked " strong { (authors) } " authors. Deleted " strong { (deleted) } " stale recipes."
        }
        @if !errors.is_empty() {
            h2 { "Errors" }
            ul {
                @for err in errors {
                    li class="error" { (err) }
                }
            }
        }
        a href="/admin" { "← Back to admin" }
    }
}

pub fn admin_simple_result_page(title: &str, message: &str) -> Markup {
    html! {
        h1 { (title) }
        p { (message) }
        a href="/admin" { "← Back to admin" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_recipe_for_cooking() {
        let (html, ingredients, _) = parse_and_render_cooklang(
            "Rinse @red lentils{150%g}.\n\nAdd @coconut <b>oil</b>{} and cook for ~{10%minutes}.\n\nRest ~{2%days}.",
        );
        // Cooking order, not alphabetical
        assert_eq!(ingredients[0], ("red lentils".to_string(), "150 g".to_string()));
        assert!(ingredients[1].0.starts_with("coconut"));

        assert!(html.0.contains(r#"<span class="step-number">2</span>"#));
        assert!(html.0.contains(r#"<button type="button" class="timer" data-seconds="600">⏱ 10 minutes</button>"#));
        // Nothing to count down, so not a button
        assert_eq!(html.0.matches("<button").count(), 1);
        assert!(html.0.contains("2 days"));
        assert!(!html.0.contains("<b>"));
    }

    #[test]
    fn excerpt_starts_with_the_first_real_step() {
        let html = recipe_excerpt("Start here.\n\nHeat @oil{1%tbsp} <b> in a #pan{} for ~{3%min}.").0;
        assert!(html.starts_with(r#"Heat <span class="ingredient">oil</span> &lt;b&gt; in a"#), "{html}");
        assert!(html.contains(r#"<span class="equipment">pan</span>"#));
        assert!(html.contains(r#"<span class="timer">3 min</span>"#));
        assert!(!html.contains("tbsp"));
    }

    #[test]
    fn form_shows_example_only_as_placeholder() {
        let new = recipe_form_page(&RecipeFields::EMPTY, None).into_string();
        assert!(new.contains(r#"placeholder="Mix @bread flour"#));
        assert!(new.contains(r#"required></textarea>"#));
        assert!(!new.contains("src=\"/blob/"));

        let fields = RecipeFields { content: "Boil <eggs>", image_cid: Some("abc"), ..RecipeFields::EMPTY };
        let edit = edit_recipe_form_page("me.test", "r1", &fields, None).into_string();
        assert!(edit.contains("Boil &lt;eggs&gt;</textarea>"));
        assert!(edit.contains(r#"src="/blob/abc""#));
    }

    #[test]
    fn lists_an_ingredient_once_when_mentioned_again() {
        let (_, ingredients, _) = parse_and_render_cooklang("Chop @onion{1}.\n\nFry the @onion{} with @salt{}.\n\nAdd @onion{2}.");
        let names: Vec<_> = ingredients.iter().map(|(name, qty)| format!("{name} {qty}")).collect();
        assert_eq!(names, ["onion 1", "salt ", "onion 2"]);
    }

    #[test]
    fn offers_the_languages_there_are() {
        let settings = |tags: &[&str]| {
            let tags: Vec<_> = tags.iter().map(|tag| tag.to_string()).collect();
            language_settings(&tags).into_string()
        };
        let both = settings(&["pt-BR", "en", "xx"]);
        assert!(both.contains("Português") && both.contains("English") && !both.contains("xx"));
        assert!(settings(&["pt", "pt-PT", "xx"]).is_empty());
        assert!(settings(&[]).is_empty());
    }

    #[test]
    fn form_keeps_a_language_it_does_not_offer() {
        let form = |language| recipe_form_page(&RecipeFields { language, ..RecipeFields::EMPTY }, None).into_string();
        assert!(form(None).contains("data-suggest>"));
        assert!(form(Some("pt")).contains(r#"<option value="pt" selected>"#));
        assert!(form(Some("pt-BR")).contains(r#"<option value="pt-BR" selected>Português (pt-BR)"#));
        assert!(!form(Some("")).contains("data-suggest>"));
    }

    #[test]
    fn formats_total_time() {
        assert_eq!(format_minutes(45), "45 min");
        assert_eq!(format_minutes(120), "2 h");
        assert_eq!(format_minutes(95), "1 h 35 min");
    }

    #[test]
    fn time_line_is_to_scale() {
        let line = |time, prep| time_line(time, prep).into_string();
        let widths = |prep: &str, cook: &str| format!(r#"<span class="prep" style="width:{prep}%"></span><span class="cook" style="width:{cook}%"></span>"#);
        assert!(line(60, 15).contains(&widths("12.5", "37.5")));
        assert!(line(240, 60).contains(&widths("25.0", "75.0"))); // stops at the full row
        assert!(line(30, 45).contains(&widths("25.0", "0.0"))); // more preparation than total
        assert!(line(0, 0).is_empty());
    }

    #[test]
    fn shortens_spoon_units() {
        assert_eq!(short_units("1 tablespoon"), "1 tbsp");
        assert_eq!(short_units("2 teaspoons"), "2 tsp");
        assert_eq!(short_units("150 g"), "150 g");
    }
}
