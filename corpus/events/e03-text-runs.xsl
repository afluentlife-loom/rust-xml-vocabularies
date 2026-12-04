<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/>
<xsl:template match='/'><t>a<xsl:text>b</xsl:text>c<xsl:for-each select='cat/*'><xsl:value-of select='@id'/>-<xsl:value-of select='@flag'/></xsl:for-each>end</t></xsl:template>
</xsl:stylesheet>
