;;;; tools/xslt-engine-answers.lisp — the oracle of the runtime XSLT
;;;; compiler's XSLT run (plan-0039, crates/xpath-ir/examples/xslt.rs): the
;;;; CL engine's answer for EVERY W3C XSLT 3.0 case that
;;;; tools/rust-stylesheet-ratchet.lisp's CASE-SHAPE accepts and the engine
;;;; compiles — the AOT ratchet's own filter and ENGINE-ANSWER, without the
;;;; printer, so the door cases are measured too.
;;;;
;;;; Usage, in a cl-xml-vocabularies tree (cold sbcl, its own source registry):
;;;;   CL_SOURCE_REGISTRY="$PWD//:" sbcl --dynamic-space-size 3072 --non-interactive \
;;;;     --eval '(load "tools/rust-stylesheet-ratchet.lisp")' \
;;;;     --load PATH/TO/rust-xml-vocabularies/tools/xslt-engine-answers.lisp \
;;;;     --eval '(cl-xml-vocabularies/rust-ratchet::answers "/tmp/xslt-oracle/")'
;;;; then
;;;;   tools/xslt-ratchet.sh, or xpath-ir's `xslt' example over the directory
;;;;   (its header: XDM_CORPUS_ROOT=SUITE-ROOT, the oracle directory,
;;;;   [--aot docs/ratchet-cases.tsv]) — SUITE-ROOT the W3C XSLT 3.0 suite's
;;;;   directory, as tools/ratchet.sh's OUT/corpus-root names it. This file
;;;;   names no cargo package: its name is the workspace's prefix setting's
;;;;   (tools/crate-names.py), which no Lisp file is rewritten to follow.
;;;;
;;; and OUT/expected/<module>.txt, as the ratchet writes them.
;;;
;;; THE DIRECTORY NAMES NO HOST (plan-0070 S3, plan-0068 F1/R-1), so its
;;; digest ($XSLT_ENGINE_ANSWERS in docs/frozen-inputs.tsv) is the answers'
;;; wherever they were made: manifest.tsv's stylesheet and file-source paths
;;; are relative to the suite root (XSLT30-ROOT, the root tools/ratchet.sh
;;; hands its runner as XDM_CORPUS_ROOT), an inline source's relative to OUT;
;;; and where an answer prints the suite root (a base URI, a document URI in
;;; an error message) it is written as *CORPUS-ROOT-MARK*. examples/xslt.rs
;;; joins the paths with $XDM_CORPUS_ROOT and OUT, and puts the root back
;;; into the answer before it compares. An answer is written as the engine
;;; gave it otherwise: since cl plan-0076 an error message prints a value's
;;; lexical form, never an identity address (date-053's XTDE1030 and
;;; error-2230a's XTTE2230 printed `#<… {801B74DAF3}>', which moved from run
;;; to run), so plan-0070's mask of error answers is withdrawn (cl plan-0076
;;; R1, plan-0081 S3).
(in-package #:cl-xml-vocabularies/rust-ratchet)

(defparameter *corpus-root-mark* "{XDM_CORPUS_ROOT}"
  "What an answer holds where the engine printed the suite root.")

(defun relative-to (path root)
  "PATH's namestring after ROOT's (a directory namestring ending in /);
   an error if PATH is not under ROOT."
  (let ((p (namestring path)))
    (assert (and (> (length p) (length root)) (string= root p :end2 (length root)))
            () "~a is not under ~a" p root)
    (subseq p (length root))))

(defun unrooted (text root)
  "TEXT with every occurrence of ROOT (no trailing /) replaced by *CORPUS-ROOT-MARK*."
  (with-output-to-string (o)
    (loop with start = 0
          for i = (search root text :start2 start)
          while i
          do (write-string text o :start start :end i)
             (write-string *corpus-root-mark* o)
             (setf start (+ i (length root)))
          finally (write-string text o :start start))))

;;; ONE LINE, WHEREVER IT IS MADE (cl plan-0718): a condition's text is
;;; printed by SBCL's pretty printer, which breaks a long line at the right
;;; margin and indents what follows to the column it broke at; the newline
;;; was then written as a space, and the indentation kept. The break is
;;; taken over the text as printed, with the suite root still in it, so an
;;; answer naming a file under the root (import-schema-185a, -b, -c:
;;; XTSE0220's `Failed to find the TRUENAME of …') carried one space more
;;; for each character the host's root is longer: one host's root, one
;;; character shorter than another's, made the directory 3 bytes short. No
;;; margin, no break.
(defun condition-text (condition)
  "CONDITION's report on one line, as no host's paths can move it: printed
   with no right margin, so the pretty printer breaks no line, and any
   newline the report writes itself as a space."
  (let ((*print-right-margin* most-positive-fixnum))
    (substitute #\Space #\Newline (princ-to-string condition))))

;;; THE WIDER SHAPE (cl plan-0601 R2): CASE-SHAPE is the AOT ratchet's, and
;;; it skips every case with stylesheet parameters, an initial mode, or no
;;; source and no initial template — 1,944 of CL's passes (cl plan-0592 F2).
;;; The run-time compiler's run can be handed all three (Invocation's
;;; params, mode, template_params, tunnel_params; transform.rs's default
;;; entry), so this oracle asks them as CL's xslt30 driver does: a case's
;;; run-time parameters, its environment's and its test's (the test's win
;;; by name), each SELECT cast to its `as' (CATALOG-PARAM-EXPRESSION); an
;;; initial template's or mode's own parameters, tunnel or not; an initial
;;; mode by its expanded name; no source and no initial template the
;;; implicit entry of XSLT 3.0 §2.3.4. Still skipped, by reason: static
;;; parameters (read before compilation, which the run's compile_text has
;;; no door for), an initial mode with a selection, a parameter text the
;;; manifest cannot hold, and CASE-SHAPE's other reasons.

(defun case-param-entries (kind params)
  "The manifest's entries for PARAMS, catalog <param> elements: (KIND NAME
   EXPRESSION) each, NAME expanded against the catalog's prefixes, the
   EXPRESSION its select cast to its `as' — what the run evaluates with no
   context, as CL's driver evaluates it."
  (loop for p in params
        for name = (attr p "name")
        for select = (attr p "select")
        when (and name select)
          collect (list kind
                        (cl-xml-vocabularies/test::expand-catalog-qname name p)
                        (cl-xml-vocabularies/test::catalog-param-expression select (attr p "as")))))

(defun wide-case-shape (ts-root tc ts-dir out-dir)
  "(values STYLESHEET-PATH SOURCE-PATH INITIAL-TEMPLATE INLINE-P ENTRIES MODE)
   for a case the run-time compiler's run is asked — CASE-SHAPE's values,
   then ENTRIES, the case's parameters as CASE-PARAM-ENTRIES writes them
   (kind p a stylesheet parameter, s a static one, t a template parameter,
   u a tunnel one),
   and MODE, the initial mode's expanded name or NIL — or (values NIL
   REASON) for one it skips."
  (let* ((test (find-first-child tc "test"))
         (env-ref (let ((e (find-first-child tc "environment"))) (and e (attr e "ref"))))
         (env-elem (or (and env-ref (find-env-by-name ts-root env-ref))
                       (find-first-child tc "environment")))
         (stylesheets (and test (find-children test "stylesheet")))
         (env-stylesheet (and env-elem (find-first-child env-elem "stylesheet")))
         (source (and env-elem (find-first-child env-elem "source")))
         (it (and test (find-first-child test "initial-template")))
         (im (and test (find-first-child test "initial-mode")))
         (own (and test (find-children test "param")))
         (inherited (and env-elem
                         (remove-if (lambda (p) (find (attr p "name") own :key (lambda (q) (attr q "name")) :test #'equal))
                                    (find-children env-elem "param"))))
         (static-p (lambda (p) (member (attr p "static") '("yes" "true" "1") :test #'equal)))
         (holder (or im it))
         (entries (append (case-param-entries "p" (remove-if static-p (append inherited own)))
                          (case-param-entries "s" (remove-if-not static-p (append inherited own)))
                          (and holder
                               (loop for p in (find-children holder "param")
                                     for tunnel = (member (attr p "tunnel") '("yes" "true" "1") :test #'equal)
                                     append (case-param-entries (if tunnel "u" "t") (list p))))))
         (ss (if stylesheets (attr (first stylesheets) "file") (and env-stylesheet (attr env-stylesheet "file"))))
         (ss-path (and ss (merge-pathnames ss ts-dir)))
         (mode (and im (cl-xml-vocabularies/test::expand-catalog-qname (attr im "name") im))))
    (cond
      ((null test) (values nil "no <test>"))
      ((and im (attr im "select")) (values nil "initial-mode select"))
      ((and im (null (attr im "name"))) (values nil "initial-mode without a name"))
      ((and it (position #\: (attr it "name"))
            (not (equal (attr it "name") "xsl:initial-template")))
       (values nil "initial-template with another prefix"))
      ((some (lambda (e) (some (lambda (f) (find-if (lambda (c) (member c '(#\Tab #\Newline #\Return #.(code-char 30) #.(code-char 31)))) f))
                               (rest e)))
             entries)
       (values nil "a parameter text with a control character"))
      ((find-first-child test "initial-function") (values nil "initial-function"))
      ((find-first-child test "initial-match-selection") (values nil "initial-match-selection"))
      ((find-first-child test "package") (values nil "packages"))
      ((> (length stylesheets) 1) (values nil "several stylesheets"))
      ((null ss-path) (values nil "no stylesheet"))
      ((not (probe-file ss-path)) (values nil "stylesheet file missing"))
      ;; No source: the focus is absent (XSLT 3.0 §2.3.4); with no initial
      ;; template and no mode, transform's implicit entry is
      ;; xsl:initial-template (%IMPLICIT-INITIAL-TEMPLATE).
      ((null source) (values ss-path nil (and it (attr it "name")) nil entries mode))
      ((not (equal (attr source "role") ".")) (values nil "source role is not ."))
      ((attr source "select") (values nil "source select"))
      ((equal (attr source "streamable") "true") (values nil "streamed source"))
      ((member (attr source "validation") '("strict" "lax") :test #'equal) (values nil "validated source"))
      (t
       (let* ((content (find-first-child source "content"))
              (src-path (cond ((attr source "file") (merge-pathnames (attr source "file") ts-dir))
                              (content
                               (let ((p (merge-pathnames (format nil "inline/~a.xml" (attr tc "name")) out-dir)))
                                 (ensure-directories-exist p)
                                 (with-open-file (o p :direction :output :if-exists :supersede :external-format :utf-8)
                                   (write-string (cl-xml-vocabularies/dom:string-value content) o))
                                 p))
                              (t nil))))
         (cond ((null src-path) (values nil "source without file or content"))
               ((not (probe-file src-path)) (values nil "source file missing"))
               (t (values ss-path src-path (and it (attr it "name")) (and content t) entries mode))))))))

(defun wide-engine-answer (ss-doc src-doc compiled ts-root tc &key initial-template initial-mode)
  "ENGINE-ANSWER's (values STATUS TEXT), the transform given what CL's
   xslt30 driver gives it from TC: its run-time parameters
   (TEST-CASE-PARAMETERS), the initial template's or mode's own
   (INITIAL-INVOCATION-PARAMETERS), INITIAL-MODE, and xsl:evaluate enabled
   (:enable-dynamic-evaluation t — the driver runs the suite's own
   material as a trusted caller). The result serialized as ENGINE-ANSWER
   serializes it."
  (let* ((test (find-first-child tc "test"))
         (env-ref (let ((e (find-first-child tc "environment"))) (and e (attr e "ref"))))
         (env (cl-xml-vocabularies/test::case-environment-element ts-root tc env-ref)))
    (handler-case
        (sb-ext:with-timeout *engine-seconds*
          (let* ((spec (or (slot-value compiled 'cl-xml-vocabularies/xslt::output-spec)
                           (cl-xml-vocabularies/xslt::make-xslt-output-spec)))
                 (spec (let ((s (cl-xml-vocabularies/xslt::copy-xslt-output-spec spec)))
                         (setf (cl-xml-vocabularies/xslt::xslt-output-spec-method-declared s) t)
                         s))
                 (result (let ((cl-xml-vocabularies/fn::*fixed-current-datetime* (ratchet-now)))
                           (cl-xml-vocabularies/xslt::transform
                            ss-doc src-doc
                            :initial-template initial-template
                            :initial-mode initial-mode
                            :parameters (cl-xml-vocabularies/test::test-case-parameters test nil env)
                            :static-parameters (cl-xml-vocabularies/test::test-case-parameters test t env)
                            :template-params (cl-xml-vocabularies/test::initial-invocation-parameters test nil)
                            :tunnel-params (cl-xml-vocabularies/test::initial-invocation-parameters test t)
                            :enable-dynamic-evaluation t))))
            (values :ok (if (stringp result) result
                            (cl-xml-vocabularies/xslt::serialize-result result spec compiled)))))
      (sb-ext:timeout () (values :error "timeout"))
      (error (e) (values :error (condition-text e))))))

(defun manifest-entries (entries)
  "ENTRIES (CASE-PARAM-ENTRIES's lists) as the manifest's ninth column:
   KIND US NAME US EXPRESSION each, RS between; `-' for none."
  (if entries
      (format nil (format nil "~~{~~{~~a~a~~a~a~~a~~}~~^~a~~}" (code-char 31) (code-char 31) (code-char 30))
              entries)
      "-"))

(defun sets-cl-does-not-run ()
  "The test sets CL's verdicts (docs/xslt30-verdicts.tsv, the tree the
   image runs in) mark N/A whole — regex-classes, regex-syntax-xslt20 and
   unicode-90 at cl 512ee612. None was asked before the shape widened; with
   their parameters asked, unicode-90's documents (53 MB each) exhaust a
   3 GB image, and no case of them is a CL pass to agree with."
  (with-open-file (in "docs/xslt30-verdicts.tsv" :external-format :utf-8 :if-does-not-exist nil)
    (and in
         (loop for line = (read-line in nil)
               while line
               for f = (uiop:split-string line :separator '(#\Tab))
               when (and (equal (second f) "*") (equal (third f) "N/A"))
                 collect (first f)))))

(defparameter *oracle-engine-seconds* 600
  "The least per-case limit ANSWERS runs the engine under (cl plan-0718).
   The ratchet's *ENGINE-SECONDS* (60) is a budget for a run; an oracle's
   answer must not depend on how fast or how loaded the host making it is,
   and a case that ends only past 60 s on a slow host would be written
   `timeout' there and its answer elsewhere.")

(defun answers (out-dir &key sets)
  "Write OUT-DIR's manifest.tsv, expected/, inline/, skipped.tsv,
   options.tsv and cl-verdicts.tsv (CL's docs/xslt30-verdicts.tsv) for every W3C XSLT 3.0 case WIDE-CASE-SHAPE accepts and the
   engine compiles: CL's answer each by WIDE-ENGINE-ANSWER. A manifest row
   is ten columns: case, set, module, stylesheet, source, ok|error,
   inline|file, initial template, parameters (MANIFEST-ENTRIES), initial
   mode; options.tsv says what the run must match (xsl:evaluate enabled).
   (values N OK ERR REFUSED SKIPPED) as a list."
  (let* (;; a case's limit long enough that no answer is the host's speed
         ;; (cl plan-0718: catalog-005 and -007 take about 60 s here on a
         ;; loaded x86-64 host, and one answered `timeout' at the ratchet's 60)
         (*engine-seconds* (max *engine-seconds* *oracle-engine-seconds*))
         (out-dir (pathname (concatenate 'string (string-right-trim "/" (namestring out-dir)) "/")))
         (catalog (parse-catalog)) (n 0) (ok 0) (err 0) (refused 0) (skipped 0)
         (root (string-right-trim "/" (namestring (xslt30-root))))
         (root/ (concatenate 'string root "/"))
         (out/ (namestring out-dir))
         (not-run (sets-cl-does-not-run)))
    (ensure-directories-exist (merge-pathnames "expected/" out-dir))
    (with-open-file (o (merge-pathnames "options.tsv" out-dir) :direction :output :if-exists :supersede :external-format :utf-8)
      (format o "evaluate~Cyes~%" #\Tab))
    ;; CL's own verdicts against the W3C expectations, beside its answers:
    ;; tools/xslt-ratchet.sh counts the CL passes route A agrees on (a
    ;; SAME on a case CL fails is CL-FAIL, decision 620)
    (uiop:copy-file "docs/xslt30-verdicts.tsv" (merge-pathnames "cl-verdicts.tsv" out-dir))
    (with-open-file (m (merge-pathnames "manifest.tsv" out-dir) :direction :output :if-exists :supersede :external-format :utf-8)
      (with-open-file (sk (merge-pathnames "skipped.tsv" out-dir) :direction :output :if-exists :supersede :external-format :utf-8)
        (dolist (entry catalog)
          (destructuring-bind (set-name . ts-path) entry
            (when (or (null sets) (member set-name sets :test #'string=))
              (let* ((ts-doc (parse-xml-file ts-path))
                     (ts-root (cl-xml-vocabularies/dom:document-element ts-doc))
                     (ts-dir (make-pathname :defaults ts-path :name nil :type nil)))
                (dolist (tc (find-children ts-root "test-case"))
                  (incf n)
                  (multiple-value-bind (ss-path src-path initial-template inline-p entries mode)
                      (if (member set-name not-run :test #'string=)
                          (values nil "a set CL does not run (N/A)")
                          (wide-case-shape ts-root tc ts-dir out-dir))
                    (if (null ss-path)
                        (progn (incf skipped) (format sk "~a~C~a~C~a~%" set-name #\Tab (attr tc "name") #\Tab src-path))
                        (let ((name (module-name set-name (attr tc "name"))))
                          (handler-case
                              (sb-ext:with-timeout (+ *engine-seconds* 10)
                                (let* ((ss-doc (parse-xml-file ss-path))
                                       (compiled (handler-case
                                                     (cl-xml-vocabularies/xslt::compile-stylesheet
                                                      ss-doc :base-uri (make-pathname :defaults ss-path :name nil :type nil)
                                                      :static-parameters
                                                      (cl-xml-vocabularies/test::test-case-parameters
                                                       (find-first-child tc "test") t
                                                       (cl-xml-vocabularies/test::case-environment-element
                                                        ts-root tc (let ((e (find-first-child tc "environment"))) (and e (attr e "ref"))))))
                                                   (error (e) e))))
                                  ;; a stylesheet CL refuses is asked too, its
                                  ;; answer the refusal (cl plan-0601 R2: 576
                                  ;; CL passes are refusals, cl plan-0592 F2)
                                  (progn
                                      (multiple-value-bind (status answer)
                                          (if (typep compiled 'condition)
                                              (progn (incf refused)
                                                     (values :error (condition-text compiled)))
                                              (wide-engine-answer ss-doc
                                                                  (and src-path
                                                                       (if inline-p
                                                                           (cl-xml-vocabularies/dom:parse-xml
                                                                            (uiop:read-file-string src-path :external-format :utf-8)
                                                                            :location (merge-pathnames "inline.xml" ts-dir))
                                                                           (parse-xml-file src-path)))
                                                                  compiled ts-root tc
                                                                  :initial-template initial-template :initial-mode mode))
                                        (if (eq status :ok) (incf ok) (incf err))
                                        (with-open-file (o (merge-pathnames (format nil "expected/~a.txt" name) out-dir)
                                                           :direction :output :if-exists :supersede :external-format :utf-8)
                                          (write-string (unrooted answer root) o)
                                          (when (eq status :ok) (terpri o)))
                                        (format m "~{~a~^	~}~%"
                                                (list (attr tc "name") set-name name
                                                      (relative-to ss-path root/)
                                                      (cond ((null src-path) "-")
                                                            (inline-p (relative-to src-path out/))
                                                            (t (relative-to src-path root/)))
                                                      (string-downcase (symbol-name status))
                                                      (if inline-p "inline" "file") (or initial-template "-")
                                                      (manifest-entries entries) (or mode "-")))
                                        (finish-output m)))))
                            (sb-ext:timeout () (incf err) (format sk "~a~C~a~Ctimeout~%" set-name #\Tab (attr tc "name") #\Tab))
                            ;; a case the worker's 3 GB image cannot hold
                            ;; (unicode-90's documents, asked since the
                            ;; parameters are) is skipped by its reason
                            (storage-condition () (incf err) (sb-ext:gc :full t)
                              (format sk "~a~C~a~Cheap exhausted~%" set-name #\Tab (attr tc "name") #\Tab))
                            (error (e) (incf err) (format sk "~a~C~a~Cerror ~a~%" set-name #\Tab (attr tc "name") #\Tab
                                                          (condition-text e))))))))
                (format t "~&  ~a: n ~a ok ~a err ~a refused ~a skipped ~a~%" set-name n ok err refused skipped)
                (finish-output)
                (sb-ext:gc :full t)))))))
    (list n ok err refused skipped)))
