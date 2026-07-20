lang: mast/2
spec: md
title: Markdown to HTML conversion
status: retired
version: 5

Define
  input_document: a UTF-8 string containing CommonMark markdown
  output_document: a UTF-8 string containing valid HTML5
  block_element: a paragraph, heading, list, code block, or blockquote
  inline_element: emphasis, strong, code span, link, or image

Rule R1 [retired]
  Given {input_document} contains a heading line starting with 1-6 hash characters
  Then emit the corresponding h1-h6 HTML tag in {output_document}
    level: number of leading hashes determines heading level

Rule R2 [retired]
  Given {input_document} contains a blank-line-separated paragraph
  Then wrap the text in a p tag in {output_document}
    whitespace: collapse internal whitespace to single spaces

Rule R3 [retired]
  Given {input_document} contains a fenced code block
  Then emit a pre and code tag pair in {output_document}
    language: if info string present, add class attribute
    escaping: HTML-escape all content inside the code block

Rule R4 [retired]
  Given {input_document} contains an unordered list
  Then emit a ul with li children in {output_document}
    nesting: nested lists produce nested ul elements
    marker: dash, plus, or asterisk accepted

Rule R5 [retired]
  Given {input_document} contains an ordered list
  Then emit an ol with li children in {output_document}
    start: use the first item number as the start attribute

Rule R6 [retired]
  Given {input_document} contains {inline_element} markers
  Then apply the corresponding HTML tags
    precedence: code spans processed before emphasis

Rule R7 [retired]
  Given {input_document} contains a link
  Then emit an anchor tag with href in {output_document}
    sanitization: reject javascript: URLs

Rule R8 [retired]
  Given {input_document} contains an image
  Then emit an img tag with src and alt in {output_document}
    alt: use the bracket text as alt attribute
