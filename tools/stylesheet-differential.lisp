;;;; The Lisp side of the compiled-stylesheet differential.
;;;;
;;;; Usage (from tools/stylesheet-differential.sh, never by hand):
;;;;   sbcl --non-interactive --load ~/quicklisp/setup.lisp \
;;;;        --load tools/stylesheet-differential.lisp --end-toplevel-options \
;;;;        OUT-FILE STYLESHEET.xsl SOURCE.xml
;;;;
;;;; Run the engine's own `transform' on STYLESHEET over SOURCE, serialize
;;;; the result with the stylesheet's xsl:output (method declared, so an
;;;; xhtml root does not switch methods), write the text to OUT-FILE. The
;;;; shell driver compares it with the compiled Rust crate's output.

(require :asdf)
(asdf:load-system "cl-xml-vocabularies/impl")

(defun %argv-after-script ()
  (let ((tail (member "--end-toplevel-options" sb-ext:*posix-argv* :test #'string=)))
    (if tail (cdr tail) (last sb-ext:*posix-argv* 3))))

(destructuring-bind (out-file xsl-file xml-file) (%argv-after-script)
  (let* ((xsl (cl-xml-vocabularies/dom::parse-xml (pathname xsl-file)))
         (xml (cl-xml-vocabularies/dom::parse-xml (pathname xml-file)))
         (compiled (cl-xml-vocabularies/xslt::compile-stylesheet
                    xsl :base-uri (format nil "file://~a" xsl-file)))
         (spec (slot-value compiled 'cl-xml-vocabularies/xslt::output-spec))
         (result (cl-xml-vocabularies/xslt::transform xsl xml))
         (text (if (stringp result)
                   result
                   (cl-xml-vocabularies/xslt::serialize-result result spec))))
    (with-open-file (o out-file :direction :output :if-exists :supersede :external-format :utf-8)
      (write-string text o)
      (terpri o))
    (format t "stylesheet-differential: ~a over ~a -> ~a (~d chars)~%"
            (file-namestring xsl-file) (file-namestring xml-file) out-file (length text))))
