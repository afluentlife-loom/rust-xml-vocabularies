;;;; The Lisp side of the identity differential.
;;;;
;;;; Usage (from tools/identity-differential.sh, never by hand):
;;;;   sbcl --non-interactive --load ~/quicklisp/setup.lisp \
;;;;        --load tools/identity-differential.lisp OUT-DIR FILE...
;;;;
;;;; For every FILE: parse it with the engine's DOM parser, serialize the
;;;; document with the engine's XML output method (omit-xml-declaration
;;;; yes, everything else default) and write the text to OUT-DIR/NAME.cl.
;;;; A file the engine refuses writes OUT-DIR/NAME.cl.error instead. The
;;;; shell driver compares each against the kernel's output for the same
;;;; file. This is the cheapest surface the kernel and the engine share
;;;; (tree.rs + serialize.rs against dom + xslt serialize-result); the
;;;; stylesheet differential of step 3/4 builds on the same shape.

(require :asdf)
(asdf:load-system "cl-xml-vocabularies/impl")

(defun %argv-after-script ()
  ;; sbcl passes everything after --load FILE as positional arguments
  ;; once the option parser sees a bare argument, and also under --end-toplevel-options.
  (let* ((argv sb-ext:*posix-argv*)
         (tail (member "--end-toplevel-options" argv :test #'string=)))
    (if tail (cdr tail) (last argv (max 0 (- (length argv) 1))))))

(defun %serialize-file (path)
  (let* ((text (with-open-file (in path :external-format :utf-8)
                 (let ((s (make-string (file-length in))))
                   (subseq s 0 (read-sequence s in)))))
         (doc (cl-xml-vocabularies/dom::parse-xml text))
         ;; METHOD-DECLARED: without it the engine applies XSLT 3.0 §26.1's
         ;; default-method rule and an xhtml:html document goes out by the
         ;; XHTML method (with its <meta http-equiv>), which the kernel
         ;; does not have yet — the differential is of the XML method.
         (spec (cl-xml-vocabularies/xslt::make-xslt-output-spec
                :omit-xml-declaration t :method-declared t)))
    (cl-xml-vocabularies/xslt::serialize-result doc spec)))

(let* ((args (%argv-after-script))
       (out-dir (pathname (concatenate 'string (string-right-trim "/" (first args)) "/")))
       (files (rest args)))
  (ensure-directories-exist out-dir)
  (dolist (file files)
    (let* ((name (with-output-to-string (s)   ; "/" -> "__", as the shell does
                   (loop for c across (string-left-trim "/" file)
                         do (if (char= c #\/) (write-string "__" s) (write-char c s)))))
           (ok (merge-pathnames (concatenate 'string name ".cl") out-dir))
           (bad (merge-pathnames (concatenate 'string name ".cl.error") out-dir)))
      (handler-case
          (let ((text (%serialize-file file)))
            (with-open-file (out ok :direction :output :if-exists :supersede
                                    :external-format :utf-8)
              (write-string text out)
              (terpri out)))
        (error (e)
          (with-open-file (out bad :direction :output :if-exists :supersede
                                   :external-format :utf-8)
            (format out "~A~%" e))))))
  (format t "identity-differential: ~D file~:P serialized into ~A~%"
          (length files) (namestring out-dir)))
