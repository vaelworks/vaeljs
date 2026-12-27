;;; vaeljs-mode.el --- Major modes for VaelJS (.vts/.vjs) scripts -*- lexical-binding: t -*-

;; Author: VaelJS contributors
;; URL: https://vaeljs.com
;; Version: 0.1.0
;; Package-Requires: ((emacs "29.1"))
;; Keywords: languages, vaeljs, typescript, javascript

;;; Commentary:

;; VaelJS major modes for Emacs 29+:
;;
;;   * `vaeljs-ts-mode' for `.vts' files — derives from the built-in
;;     `typescript-ts-mode' (tree-sitter) when available, and falls
;;     back to `js-mode' otherwise.
;;   * `vaeljs-mode' for `.vjs' files — derives from `js-mode'.
;;   * `vael.jsonc' manifests open in JSON-ts-mode / json-mode.
;;
;; Both modes add font-lock highlighting for `vael:*' and `node:'
;; module specifiers and the `Vael' global, register `vjs' /
;; `vjs-lite' in `interpreter-mode-alist', and wire the `vjs lsp'
;; language server into both Eglot (built in) and lsp-mode (when
;; installed).  See README.md in this directory for setup examples.
;;
;; The `vjs' binary must be on `PATH' for LSP support; highlighting
;; and file association work without it.

;;; Code:

(require 'js nil t)
;; Optional, Emacs 29+: tree-sitter TypeScript mode.  Loading is
;; best-effort so this file still works on builds without it.
(require 'typescript-ts-mode nil t)
(require 'json nil t)

(defgroup vaeljs nil
  "Major modes for VaelJS .vts/.vjs scripts."
  :group 'languages
  :prefix "vaeljs-")

(defcustom vaeljs-lsp-command '("vjs" "lsp")
  "Command used to start the VaelJS language server.
This is the `vjs lsp' server built into the `vjs' binary."
  :type '(repeat string)
  :group 'vaeljs)

(defvar vaeljs-font-lock-keywords
  '(("\\b\\(vael\\|node\\):\\([a-zA-Z0-9_/-]+\\)"
     (1 font-lock-keyword-face prepend)
     (2 font-lock-builtin-face prepend))
    ("\\bVael\\b" 0 font-lock-constant-face prepend))
  "Font-lock keywords added by VaelJS modes.
Highlights `vael:*' / `node:*' module specifiers (prefix and path
in different faces) and the `Vael' global on top of the base
TypeScript/JavaScript highlighting.")

(defun vaeljs--setup-font-lock ()
  "Add VaelJS font-lock keywords to the current buffer."
  (font-lock-add-keywords nil vaeljs-font-lock-keywords))

;;; Major modes

(if (fboundp 'typescript-ts-mode)
    (progn
      ;;;###autoload
      (define-derived-mode vaeljs-ts-mode typescript-ts-mode "VaelJS-TS"
        "Major mode for VaelJS `.vts' scripts (erasable TypeScript).

Derived from `typescript-ts-mode'; add VaelJS `vael:*' / `node:*'
module-specifier and `Vael' global highlighting on top."
        (vaeljs--setup-font-lock)))
  ;; Fallback for Emacs builds without `typescript-ts-mode'.
  ;;;###autoload
  (define-derived-mode vaeljs-ts-mode js-mode "VaelJS-TS"
    "Major mode for VaelJS `.vts' scripts (erasable TypeScript).

Fallback derived from `js-mode' when `typescript-ts-mode' is not
available; add VaelJS `vael:*' / `node:*' module-specifier and
`Vael' global highlighting on top."
    (vaeljs--setup-font-lock)))

;;;###autoload
(define-derived-mode vaeljs-mode js-mode "VaelJS"
  "Major mode for VaelJS `.vjs' scripts (JavaScript).

Derived from `js-mode'; add VaelJS `vael:*' / `node:*'
module-specifier and `Vael' global highlighting on top."
  (vaeljs--setup-font-lock))

(defalias 'vaeljs-js-mode 'vaeljs-mode
  "Alias for `vaeljs-mode' (the `.vjs' VaelJS mode).")

(defun vaeljs--json-mode ()
  "Open a VaelJS manifest (`vael.jsonc') as JSON with comments.
Uses `json-ts-mode' when available (Emacs 29+), else `json-mode'."
  (interactive)
  (if (fboundp 'json-ts-mode)
      (json-ts-mode)
    (json-mode)))

;;; File associations

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.vts\\'" . vaeljs-ts-mode))
;;;###autoload
(add-to-list 'auto-mode-alist '("\\.vjs\\'" . vaeljs-mode))
;;;###autoload
(add-to-list 'auto-mode-alist '("vael\\.jsonc\\'" . vaeljs--json-mode))
;;;###autoload
(add-to-list 'auto-mode-alist '("vael\\.json\\'" . vaeljs--json-mode))

;;;###autoload
(add-to-list 'interpreter-mode-alist '("vjs" . vaeljs-ts-mode))
;;;###autoload
(add-to-list 'interpreter-mode-alist '("vjs-lite" . vaeljs-ts-mode))

;;; LSP: Eglot (built in since Emacs 29)

(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs
               (cons '(vaeljs-ts-mode vaeljs-mode) vaeljs-lsp-command))
  (add-hook 'vaeljs-ts-mode-hook #'eglot-ensure)
  (add-hook 'vaeljs-mode-hook #'eglot-ensure))

;;; LSP: lsp-mode (when installed; pick Eglot *or* lsp-mode, not both)

(with-eval-after-load 'lsp-mode
  (when (and (fboundp 'make-lsp-client) (fboundp 'lsp-register-client))
    (lsp-register-client
     (make-lsp-client
      :new-connection (lsp-stdio-connection vaeljs-lsp-command)
      :major-modes '(vaeljs-ts-mode vaeljs-mode)
      :server-id 'vaeljs-lsp)))
  (add-hook 'vaeljs-ts-mode-hook #'lsp-deferred)
  (add-hook 'vaeljs-mode-hook #'lsp-deferred))

(provide 'vaeljs-mode)
;;; vaeljs-mode.el ends here
