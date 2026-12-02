;;;; The Lisp side of the XForms trace replay (cl plan-0240, decision 402).
;;;;
;;;; Usage (from tools/xforms-trace.sh, never by hand):
;;;;   sbcl --non-interactive --load ~/quicklisp/setup.lisp \
;;;;        --load tools/xforms-trace.lisp OUT-DIR SCRIPT...
;;;;
;;;; For every SCRIPT (corpus/xforms/scripts/NAME.script) this runs the CL
;;;; oracle — the FormModel of xforms/src/form-*.lisp — and writes three
;;;; files to OUT-DIR:
;;;;   NAME.form.xml  the form's source text, exactly as parsed;
;;;;   NAME.ir.xml    the compiled-form IR the CL compiler (XSLT, AOT) made
;;;;                  of it, serialized: what crates/xforms reads, since the
;;;;                  compiler stays in the Lisp image (decision 402);
;;;;   NAME.trace     the trace: per step, its result, the events
;;;;                  dispatched, the messages, the change feed's batches
;;;;                  and the scene frames, one per line.
;;;; crates/xforms writes the same trace from the same three inputs; the
;;;; replay is a byte comparison, line by line (every differing line a
;;;; cell). The trace's format is written down once, in
;;;; crates/xforms/src/trace.rs, which this file follows.
;;;;
;;;; A SCRIPT's first line names the form: `form FILE' (a file under the
;;;; script's directory, ../), or `xf1 MODELS' / `xf3 MODELS' followed by
;;;; a `body BODY' line (the XF1 / XF3 pins' own wrappers, the same text).
;;;; Then one step per line, VERB KEY REST (REST to the end of the line).
;;;; An optional line before the head, `language 4.0' (cl plan-0342), makes
;;;; the model with :EXPRESSION-PROFILE :XPATH-4.0 (SCRIPT-PROFILE), its form
;;;; compiled under that profile's generation (cl plan-0364).

(require :asdf)
(asdf:load-system "cl-xml-vocabularies-xforms")

(defpackage #:xforms-trace (:use #:cl)
  (:local-nicknames (#:xf #:cl-xml-vocabularies-xforms) (#:nav #:cl-xml-vocabularies/dom)))
(in-package #:xforms-trace)

(defun argv-after-script ()
  (let* ((argv sb-ext:*posix-argv*)
         (tail (member "--end-toplevel-options" argv :test #'string=)))
    (if tail (cdr tail) (last argv (max 0 (- (length argv) 1))))))

(defun read-text (path)
  (with-open-file (in path :external-format :utf-8)
    (let ((s (make-string (file-length in))))
      (subseq s 0 (read-sequence s in)))))

(defun write-text (path text)
  (with-open-file (out path :direction :output :if-exists :supersede :external-format :utf-8)
    (write-string text out)))

(defparameter +xf1-wrapper+
  "<h:html xmlns:h='http://www.w3.org/1999/xhtml' xmlns:xf='http://www.w3.org/2002/xforms' xmlns:ev='http://www.w3.org/2001/xml-events' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:d='urn:intel-xf2-data'><h:head>~a</h:head><h:body>~a</h:body></h:html>"
  "xforms/test/xf1-form-model.lisp's XF1-FORM, verbatim.")

(defparameter +xf3-wrapper+
  "<h:html xmlns:h='http://www.w3.org/1999/xhtml' xmlns:xf='http://www.w3.org/2002/xforms' xmlns:ev='http://www.w3.org/2001/xml-events' xmlns:d='urn:intel-xf2-feed'><h:head>~a</h:head><h:body>~a</h:body></h:html>"
  "xforms/test/xf3-change-feed.lisp's XF3C-FORM, verbatim.")

(defun split-step (line)
  "LINE as (VERB KEY REST): the first two words and the rest of the line."
  (let* ((s1 (position #\Space line))
         (verb (subseq line 0 s1))
         (after (and s1 (subseq line (1+ s1))))
         (s2 (and after (position #\Space after))))
    (list verb
          (if s2 (subseq after 0 s2) after)
          (and s2 (subseq after (1+ s2))))))

(defun script-form-text (lines dir)
  "The form's source text from the script's head, and the step lines."
  (let ((head (split-step (first lines))))
    (cond ((string= (first head) "form")
           (values (read-text (merge-pathnames (second head) dir)) (rest lines)))
          (t (let ((models (format nil "~a~@[ ~a~]" (second head) (third head)))
                   (body (let ((b (split-step (second lines))))
                           (assert (string= (first b) "body"))
                           (format nil "~@[~a~]~@[ ~a~]" (second b) (third b)))))
               (values (format nil (if (string= (first head) "xf1") +xf1-wrapper+ +xf3-wrapper+)
                               models (if (string= body "-") "" body))
                       (cddr lines)))))))

(defun script-profile (lines)
  "The expression profile a script's LINES ask for: :XPATH-4.0 when the
   first is `language 4.0' (cl plan-0342), as crates/xforms's
   trace::script_language asks HostOptions for XPath 4.0; else NIL, the
   default profile."
  (and (equal (first lines) "language 4.0") :xpath-4.0))

;;; ------------------------------------------------------------ the trace

(defun esc (s)
  "S on one line: \\ as \\\\, newline \\n, tab \\t, carriage return \\r."
  (with-output-to-string (o)
    (loop for c across (princ-to-string s)
          do (case c
               (#\\ (write-string "\\\\" o))
               (#\Newline (write-string "\\n" o))
               (#\Tab (write-string "\\t" o))
               (#\Return (write-string "\\r" o))
               (t (write-char c o))))))

(defun node-label (fm node)
  "NODE as the trace names it: the instance's key, then a step per
   ancestor-or-self element (LOCAL[k], k among its parent's element
   children of that name) or attribute (@LOCAL); `detached' for a node no
   instance holds."
  (if (null node)
      "-"
      (let ((inst (xf::node-instance fm node))
            (steps '()))
        (loop for n = node then (nav:parent-node n)
              while (and n (member (nav:node-type n) '(:element :attribute :text)))
              do (push (case (nav:node-type n)
                         (:attribute (format nil "@~a" (nav:local-name n)))
                         (:text "text()")
                         (t (let* ((p (nav:parent-node n))
                                   (same (and p (remove-if-not (lambda (c) (and (eq (nav:node-type c) :element)
                                                                                (equal (nav:local-name c) (nav:local-name n))
                                                                                (equal (nav:namespace-uri c) (nav:namespace-uri n))))
                                                               (nav:child-nodes p))))
                                   (k (position n same)))
                              (format nil "~a[~a]" (nav:local-name n) (if k (1+ k) "?")))))
                       steps))
        (format nil "~a/~{~a~^/~}" (if inst (xf::fm-instance-key inst) "detached") steps))))

(defun bool (x) (if x "true" "false"))

(defun state-value (v)
  (cond ((member v '(:valid :pending :invalid)) (string-downcase (symbol-name v)))
        (t (bool v))))

(defun batch-lines (fm batch)
  (append
   (list (format nil "b ~d rebuilt=~a" (getf batch :revision) (bool (getf batch :rebuilt))))
   (loop for (key . node) in (getf batch :values)
         collect (format nil "  v ~a ~a" (or key "-") (node-label fm node)))
   (loop for (key node mip new) in (getf batch :states)
         collect (format nil "  s ~a ~a ~(~a~) ~a" (or key "-") (node-label fm node) mip (state-value new)))
   (loop for (key node after) in (getf batch :inserted)
         collect (format nil "  i ~a ~a ~a" (or key "-") (node-label fm node) (node-label fm after)))
   (loop for node in (getf batch :deleted)
         collect (format nil "  d ~a" (node-label fm node)))))

(defun outcome (c)
  "C as the trace's result line: the oracle's named conditions by name — a
   host probe's own failure (decision 459) as `probe EXPR', an operation a
   halted model refuses (decision 495) as `halted EVENT' — anything else as
   its first line. The halted condition is looked up by name, so the tool
   still loads on an oracle from before decision 495."
  (let ((halted (find-symbol "FORM-MODEL-HALTED" '#:cl-xml-vocabularies-xforms)))
    (when (and halted (find-class halted nil) (typep c halted))
      (return-from outcome
        (format nil "halted ~a" (funcall (find-symbol "FORM-MODEL-HALTED-EVENT" '#:cl-xml-vocabularies-xforms) c)))))
  (typecase c
    (xf::xforms-fatal (format nil "fatal ~a" (xf::xforms-fatal-event c)))
    (xf::probe-failed (format nil "probe ~a" (esc (xf::probe-failed-expr c))))
    (xf::lens-refused (format nil "lens ~a ~a" (xf::lens-refused-bind c) (xf::lens-refused-lens c)))
    (xf::form-model-unsupported (format nil "unsupported ~a" (xf::form-model-unsupported-what c)))
    (t (format nil "error ~a" (esc (first-line (princ-to-string c)))))))

(defun first-line (s) (subseq s 0 (or (position #\Newline s) (length s))))

(defun node-state-text (fm node)
  (if (null node)
      "-"
      (let ((s (xf::node-state fm node)))
        (format nil "relevant=~a readonly=~a required=~a valid=~a validity=~(~a~)"
                (bool (getf s :relevant)) (bool (getf s :readonly)) (bool (getf s :required))
                (bool (getf s :valid)) (getf s :validity)))))

(defun string-of (v) (if (consp v) (car v) v))

(defun run-step (fm producer verb key rest)
  "Perform one step; its result as a string. PRODUCER is a cons whose car
   holds the scene producer once a frame step made one."
  (flet ((pairs (text) (loop for w in (uiop:split-string text :separator " ")
                             for eq = (position #\= w)
                             collect (cons (subseq w 0 eq) (subseq w (1+ eq))))))
    (cond
      ((string= verb "set-value") (bool (xf::form-controller-action fm :set-value key (or rest ""))))
      ((string= verb "activate") (bool (xf::form-controller-action fm :activate key)))
      ((string= verb "set-index") (bool (xf::form-controller-action fm :set-index key (parse-integer rest))))
      ((string= verb "activate-label")
       (bool (xf::form-model-activate fm :label (format nil "~a~@[ ~a~]" key rest))))
      ((string= verb "dispatch") (bool (xf::form-model-dispatch fm key (and rest (string/= rest "-") rest))))
      ((string= verb "write")
       (let ((r (xf::form-model-set-value fm (or rest "") key)))
         (format nil "~(~a~)" r)))
      ((string= verb "perform")
       (let ((ps (pairs (format nil "~a~@[ ~a~]" key rest))))
         (xf::with-perform (fm)
           (dolist (p ps) (xf::write-value fm (first (xf::form-model-items fm (car p))) (cdr p))))
         "done"))
      ((string= verb "perform-at")
       (xf::with-perform (fm) (xf::write-value fm (first (xf::form-model-eval fm key)) (or rest "")))
       "done")
      ((string= verb "eval")
       (esc (string-of (xf::form-model-eval fm (format nil "string(~a~@[ ~a~])" key rest)))))
      ((string= verb "state")
       (node-state-text fm (let ((v (xf::form-model-eval fm (format nil "~a~@[ ~a~]" key rest))))
                             (if (consp v) (first v) v))))
      ((string= verb "validate")
       (format nil "~{~a~^ ~}" (mapcar (lambda (d) (format nil "~a:~(~a~)" (getf d :bind) (getf d :kind)))
                                      (xf::validate fm))))
      ((string= verb "value") (esc (or (xf::form-model-value fm key) "-")))
      ((string= verb "frame")
       (if (car producer)
           (xf::scene-next-frame (car producer))
           (progn (setf (car producer) (xf::make-scene-producer fm))
                  (xf::scene-first-frame (car producer)))))
      (t (error "unknown step ~a" verb)))))

(defun trace-script (script out-dir)
  (let* ((path (pathname script))
         (name (pathname-name path))
         (lines (remove-if (lambda (l) (or (zerop (length l)) (char= (char l 0) #\#)))
                           (uiop:split-string (string-right-trim '(#\Newline) (read-text path))
                                              :separator '(#\Newline))))
         (profile (script-profile lines))
         (out '()))
    (multiple-value-bind (text steps)
        (script-form-text (if profile (rest lines) lines) (merge-pathnames "../" (uiop:pathname-directory-pathname path)))
      (write-text (merge-pathnames (format nil "~a.form.xml" name) out-dir) text)
      (let* ((source (nav:parse-xml (coerce text '(simple-array character (*)))))
             ;; a `language 4.0' script's form compiled under its profile's
             ;; generation, as MAKE-FORM-MODEL compiles it when given no IR
             ;; (cl plan-0349, decision 570; cl plan-0364, decision 599)
             (ir (ignore-errors
                  (apply #'xf::compile-form source
                         (and profile (list :language-version (xf::profile-language-version profile)))))))
        (write-text (merge-pathnames (format nil "~a.ir.xml" name) out-dir)
                    (if ir
                        (cl-xml-vocabularies/eval:evaluate-xpath
                         "serialize(.)" :environment (cl-xml-vocabularies/eval:make-environment :context-item ir))
                        ""))
        (let ((fm nil) (producer (list nil)) (events 0) (messages 0) (batches 0))
          (flet ((emit (line) (push line out))
                 (deltas ()
                   (when fm
                     (let ((log (xf::form-model-event-log fm)))
                       (dolist (e (nthcdr events log)) (push (format nil "e ~a ~a" (first e) (esc (second e))) out))
                       (setf events (length log)))
                     (let ((log (xf::form-model-message-log fm)))
                       (dolist (m (nthcdr messages log)) (push (format nil "m ~a ~a" (first m) (esc (second m))) out))
                       (setf messages (length log)))
                     (let ((bs (xf::form-model-changes fm)))
                       (dolist (b (nthcdr batches bs)) (dolist (l (batch-lines fm b)) (push l out)))
                       (setf batches (length bs))))))
            (emit "> init")
            (handler-case
                (progn (setf fm (apply #'xf::make-form-model source :ir ir
                                      (and profile (list :expression-profile profile))))
                       (emit "= ok"))
              (error (c)
                (emit (format nil "= ~a" (outcome c)))
                (let ((halted (and (typep c 'xf::xforms-fatal) (xf::xforms-fatal-form-model c))))
                  (when halted (setf fm halted)))))
            (deltas)
            (when fm
              (dolist (line steps)
                (destructuring-bind (verb key rest) (split-step line)
                  (emit (format nil "> ~a" (esc line)))
                  (handler-case (let ((r (run-step fm producer verb key rest)))
                                  (if (string= verb "frame") (emit (format nil "f ~a" r)) (emit (format nil "= ~a" r))))
                    (error (c) (emit (format nil "= ~a" (outcome c)))))
                  (deltas))))))))
    (write-text (merge-pathnames (format nil "~a.trace" name) out-dir)
                (format nil "~{~a~%~}" (reverse out)))
    name))

(let* ((args (argv-after-script))
       (out-dir (pathname (concatenate 'string (string-right-trim "/" (first args)) "/"))))
  (ensure-directories-exist out-dir)
  (dolist (script (rest args))
    (format t "~&traced ~a~%" (trace-script script out-dir))))
