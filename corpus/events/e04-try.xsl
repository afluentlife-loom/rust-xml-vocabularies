<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><out><xsl:apply-templates select='cat/*'/></out></xsl:template>
<xsl:template match='*'><xsl:try><r><xsl:value-of select='@id'/></r><xsl:if test='@flag'><gone/><xsl:value-of select='xs:integer(&quot;x&quot; || @id)'/></xsl:if><xsl:catch><caught id='{@id}'/></xsl:catch></xsl:try></xsl:template>
</xsl:stylesheet>
