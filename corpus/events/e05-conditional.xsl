<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><out><xsl:apply-templates select='cat/*'/></out></xsl:template>
<xsl:template match='*'><xsl:where-populated><w><xsl:if test='@flag'><xsl:value-of select='@id'/></xsl:if></w></xsl:where-populated><e><xsl:if test='@x:k'>k</xsl:if><xsl:on-empty><none/></xsl:on-empty></e></xsl:template>
</xsl:stylesheet>
