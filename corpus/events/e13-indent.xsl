<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' xmlns:x='urn:x' exclude-result-prefixes='xs'>
<xsl:mode streamable='yes'/><xsl:output indent='yes'/>
<xsl:template match='/'><out><xsl:for-each select='cat/*'><r><n><xsl:value-of select='name'/></n></r></xsl:for-each></out></xsl:template>
</xsl:stylesheet>
