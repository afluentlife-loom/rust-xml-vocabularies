;;;; The CL side of the event differential (cl plan-0730, decision 1253):
;;;; the CL engine's structured result events over corpus/events, the oracle
;;;; crates/xpath-ir/tests/events_cl_0730.rs holds the port's events to.
;;;;
;;;; Usage (from tools/event-differential.sh, never by hand):
;;;;   sbcl --non-interactive --load ~/quicklisp/setup.lisp \
;;;;        --load tools/event-differential.lisp --end-toplevel-options CORPUS-DIR OUT-FILE
;;;;
;;;; For every NAME.xsl in CORPUS-DIR: run it in the engine with source.xml as
;;;; its STREAMED source (TRANSFORM's :streamed-source), each result document's
;;;; completion recorded as it is signalled (:on-result-complete), and write
;;;; to OUT-FILE the principal result as its events (XSLT:WALK-RESULT-EVENTS,
;;;; the vocabulary of the engine's sink protocol and of the port's
;;;; xdm::events), the completions in order, and each secondary result's
;;;; events. One line an event; adjacent text events merged (a text node's
;;;; text may arrive in pieces); a string escaped as \\ \" \n \r \t.

(require :asdf)
(asdf:load-system "cl-xml-vocabularies/impl")

(defpackage #:event-differential
  (:use #:cl)
  (:local-nicknames (#:xslt #:cl-xml-vocabularies/xslt) (#:nav #:cl-xml-vocabularies/dom)))

(in-package #:event-differential)

(defun quoted (s)
  "S in double quotes, \\ \" newline, return and tab escaped."
  (with-output-to-string (o)
    (write-char #\" o)
    (loop for c across s
          do (case c
               (#\\ (write-string "\\\\" o))
               (#\" (write-string "\\\"" o))
               (#\Newline (write-string "\\n" o))
               (#\Return (write-string "\\r" o))
               (#\Tab (write-string "\\t" o))
               (t (write-char c o))))
    (write-char #\" o)))

(defun event-lines (node)
  "NODE's events (XSLT:WALK-RESULT-EVENTS) as lines, adjacent texts merged."
  (let ((lines '()) (text nil))
    (flet ((flush () (when text (push (format nil "T ~a" (quoted text)) lines) (setf text nil))))
      (xslt:walk-result-events
       node
       (lambda (kind &rest f)
         (if (eq kind :text)
             (setf text (concatenate 'string (or text "") (first f)))
             (progn
               (flush)
               (push (ecase kind
                       (:start-document "SD")
                       (:end-document "ED")
                       (:start-element
                        (destructuring-bind (uri local prefix bindings) f
                          (format nil "SE {~a}~a ~a [~{~a~^ ~}]" uri local prefix
                                  (mapcar (lambda (b) (format nil "~a=~a" (car b) (cdr b))) bindings))))
                       (:attribute
                        (destructuring-bind (uri local prefix value) f
                          (format nil "A {~a}~a ~a ~a" uri local prefix (quoted value))))
                       (:end-element (format nil "EE {~a}~a" (first f) (second f)))
                       (:comment (format nil "C ~a" (quoted (first f))))
                       (:processing-instruction (format nil "PI ~a ~a" (first f) (quoted (second f)))))
                     lines)))))
      (flush))
    (nreverse lines)))

(defun case-lines (xsl source)
  "XSL run over SOURCE streamed: the principal's event lines, then
   `-- complete' and a line per completion in the order signalled (HREF
   METHOD, and the event count of a secondary), then each secondary's
   events under `-- secondary HREF'; or `!! CODE' for a run that failed."
  (let ((completed '()))
    (handler-case
        (multiple-value-bind (result compiled registry)
            (xslt:transform (nav:parse-xml (uiop:read-file-string xsl)) nil
                            :streamed-source source
                            :on-result-complete
                            (lambda (c)
                              (push (if (plusp (length (xslt:result-completed-href c)))
                                        (format nil "COMPLETE ~a ~a ~a" (xslt:result-completed-href c)
                                                (xslt:result-completed-method c) (xslt:result-completed-events c))
                                        (format nil "COMPLETE \"\" ~a" (xslt:result-completed-method c)))
                                    completed)))
          (declare (ignore compiled))
          (append (event-lines result)
                  (list "-- complete")
                  (reverse completed)
                  (loop for href in (sort (loop for k being the hash-keys of registry
                                                when (plusp (length k)) collect k)
                                          #'string<)
                        append (cons (format nil "-- secondary ~a" href)
                                     (event-lines (gethash href registry))))))
      (error (e)
        (list (format nil "!! ~a" (or (cl-ppcre:scan-to-strings "[A-Z]{4}[0-9]{4}" (princ-to-string e))
                                      (princ-to-string e))))))))

;; A runner that keeps the command line for itself (a pinned image) gives
;; the two arguments as EVENTS_CORPUS and EVENTS_OUT instead.
(when (uiop:getenv "EVENTS_CORPUS")
  (setf sb-ext:*posix-argv*
        (append sb-ext:*posix-argv*
                (list "--end-toplevel-options" (uiop:getenv "EVENTS_CORPUS") (uiop:getenv "EVENTS_OUT")))))

(let* ((args (rest (member "--end-toplevel-options" sb-ext:*posix-argv* :test #'string=)))
       (dir (pathname (concatenate 'string (string-right-trim "/" (first args)) "/")))
       (source (merge-pathnames "source.xml" dir))
       (cases (sort (directory (merge-pathnames "*.xsl" dir)) #'string< :key #'pathname-name)))
  (with-open-file (out (second args) :direction :output :if-exists :supersede :external-format :utf-8)
    (format out "# The CL engine's result events over corpus/events (cl plan-0730): GENERATED~%~
                 # by tools/event-differential.sh from the CL tree; regenerate, never edit.~%")
    (dolist (xsl cases)
      (format out "== ~a~%~{~a~%~}" (pathname-name xsl) (case-lines xsl source))))
  (format t "event-differential: ~d case~:p written to ~a~%" (length cases) (second args)))
