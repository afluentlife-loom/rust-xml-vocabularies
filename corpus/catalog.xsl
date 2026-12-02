<?xml version="1.0" encoding="UTF-8"?>
<!-- The first stylesheet the Lisp image compiles to Rust (step 3 of the
     Rust arc). Deliberately inside the :none/:binds escape classes:
     templates, apply-templates, for-each, if/choose, value-of, literal
     result elements with AVTs, local variables, predicates, and the
     functions position/count/concat/string/sum/not/last/name. -->
<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
  <xsl:output method="xml" omit-xml-declaration="yes" indent="no"/>

  <xsl:template match="/">
    <report owner="{catalog/@owner}" items="{count(catalog/*)}">
      <xsl:apply-templates select="catalog/book"/>
      <others>
        <xsl:for-each select="catalog/*[not(self::book)]">
          <other kind="{name()}" title="{title}"/>
        </xsl:for-each>
      </others>
      <xsl:variable name="total" select="sum(catalog/book/@price)"/>
      <total><xsl:value-of select="$total"/></total>
    </report>
  </xsl:template>

  <xsl:template match="book[@price = 0]" priority="2">
    <free id="{@id}"><xsl:value-of select="title"/></free>
  </xsl:template>

  <xsl:template match="book">
    <xsl:variable name="n" select="count(author)"/>
    <entry pos="{position()}" of="{last()}" id="{@id}">
      <xsl:attribute name="authors" select="$n"/>
      <xsl:value-of select="title"/>
      <xsl:choose>
        <xsl:when test="@format = 'paperback'">
          <xsl:text> [pb]</xsl:text>
        </xsl:when>
        <xsl:when test="$n > 1">
          <xsl:text> [</xsl:text>
          <xsl:value-of select="author" separator=", "/>
          <xsl:text>]</xsl:text>
        </xsl:when>
        <xsl:otherwise>
          <xsl:text> [</xsl:text>
          <xsl:value-of select="concat(author, ', ', @year)"/>
          <xsl:text>]</xsl:text>
        </xsl:otherwise>
      </xsl:choose>
      <xsl:if test="@year > 2020">
        <recent/>
      </xsl:if>
    </entry>
  </xsl:template>
</xsl:stylesheet>
