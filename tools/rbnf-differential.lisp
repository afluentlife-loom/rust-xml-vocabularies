;;; tools/rbnf-differential.lisp — the CL engine's CLDR number words, the oracle
;;; for crates/xdm/src/rbnf.rs (plan-0025 S3): every locale x every rule set
;;; x NUMBERS (locale, set, n, words or ERROR), then the rule-set choice
;;; (CHOICE, lang, ordinal, detail, n, words), as TSV to the file named first
;;; on the command line. tools/rbnf-differential.sh runs it.
(in-package :cl-user)
(defparameter *numbers*
  (append (loop for i from 0 to 130 collect i)
          '(-1 -42 -1000 199 200 201 999 1000 1001 1010 1100 1234 1999 2000 2001 2024 10000 10001
            12345 21000 99999 100000 100001 123456 1000000 1000001 2000000 1234567 10000000
            1000000000 1234567890 1000000000000 1000000000000000 1000000000000000000 1234567890123456789)))
(let ((out (open (second sb-ext:*posix-argv*) :direction :output :if-exists :supersede :external-format :utf-8))
      (dir (asdf:system-relative-pathname :cl-xml-vocabularies "data/cldr/rbnf/")))
  (dolist (f (sort (mapcar #'pathname-name (directory (merge-pathnames "*.xml" dir))) #'string<))
    (let ((sets (cl-xml-vocabularies/fn::rbnf-rule-sets f)))
      (when sets
        (dolist (name (gethash f cl-xml-vocabularies/fn::*rbnf-rule-set-order*))
          (dolist (n *numbers*)
            (format out "~a	~a	~d	~a~%" f name n
                    (handler-case (cl-xml-vocabularies/fn::rbnf-format n f name)
                      (error () "ERROR"))))))))
  ;; the rule-set choice: language x ordinal x detail
  (dolist (lang '("de" "fr" "it" "es" "ru" "sv" "en" "en-x-sc" "en-x-sov" "ru-x-som" "de-CH" "DE" "pt_PT" "zh-Hant" "nb" "xx" "fr-x-sof"))
    (dolist (ord '(nil t "-o" "-a" "-er" "-e" "%spellout-ordinal" "%spellout-ordinal-masculine" "%spellout-ordinal-feminine" "%spellout-cardinal"))
      (dolist (detail '(nil "-o" "-a" "%spellout-cardinal-feminine" "%spellout-ordinal-feminine"))
        (dolist (n '(1 2 5 20 21 101))
          (format out "CHOICE	~a	~a	~a	~d	~a~%" lang ord detail n
                  (handler-case (cl-xml-vocabularies/fn::int-words-in-language n "Ww" lang ord :detail detail)
                    (error () "ERROR")))))))
  (close out))
